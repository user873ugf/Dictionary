//! Aba Raio-X: a classe e a função de cada palavra de um texto.
//!
//! O modelo de cada idioma é um pacote opcional, em `raio-x/` numa das
//! pastas de dados (veja [`crate::dictionary::data_dirs`]). Ele entra na
//! memória na primeira análise e sai depois de alguns minutos sem uso. O que
//! a pessoa corrige à mão fica em `raio-x.json`, na pasta de dados do app,
//! e volta a valer quando a mesma frase aparece.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use dict_core::{Dictionary, Language};
use lang_detect::{Detector, Lang};
use serde::{Deserialize, Serialize};
use syntax_core::install;
use syntax_core::net::Network;
use syntax_core::school::{self, Class, Function};
use syntax_core::verbs::{self, Reading};
use tauri::{AppHandle, Emitter, Manager, Runtime};

/// Evento mandado às janelas quando os pacotes mudam ou um download anda.
pub const STATUS_EVENT: &str = "xray-status";
pub const CORRECTIONS_FILE: &str = "raio-x.json";

/// Tempo sem uso até o modelo sair da memória (cerca de 350 MB cada).
const IDLE: Duration = Duration::from_secs(5 * 60);
/// Frases analisadas ao mesmo tempo, no máximo.
const MAX_THREADS: usize = 4;

#[derive(Debug, Clone, Serialize)]
pub struct Package {
    pub language: Lang,
    pub installed: bool,
    pub download_mb: u32,
    pub disk_mb: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Installing {
    pub language: Lang,
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct XrayStatus {
    pub packages: Vec<Package>,
    pub installing: Option<Installing>,
    /// Erro do último download.
    pub install_error: Option<String>,
}

/// O que a pessoa escolheu no lugar do analisador, para uma palavra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Correction {
    pub language: Lang,
    pub sentence: String,
    /// Início da palavra na frase (UTF-16).
    pub offset: usize,
    /// Qual parte da contração: em "da", 0 é "de" e 1 é "a".
    pub part: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<Class>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<Function>,
}

impl Correction {
    fn same_word(&self, other: &Correction) -> bool {
        (self.language, self.offset, self.part) == (other.language, other.offset, other.part)
            && self.sentence == other.sentence
    }
}

/// Guarda a correção no lugar da anterior da mesma palavra; sem classe nem
/// função, desfaz a correção.
fn put_correction(list: &mut Vec<Correction>, new: Correction) {
    list.retain(|c| !c.same_word(&new));
    if new.class.is_some() || new.function.is_some() {
        list.push(new);
    }
}

fn apply_corrections(sentence: &mut school::Sentence, text: &str, lang: Lang, list: &[Correction]) {
    for c in list
        .iter()
        .filter(|c| c.language == lang && c.sentence == text)
    {
        let word = sentence
            .words
            .iter()
            .enumerate()
            .filter(|(_, w)| w.offset == c.offset)
            .nth(c.part)
            .map(|(i, _)| i);
        if let Some(word) = word {
            sentence.correct(word, c.class, c.function);
        }
    }
}

struct Loaded {
    network: Arc<Network>,
    last_use: Instant,
}

#[derive(Default)]
pub struct XrayState {
    loaded: Mutex<HashMap<Lang, Loaded>>,
    installing: Mutex<Option<Installing>>,
    install_error: Mutex<Option<String>>,
    cancel: AtomicBool,
    corrections: Mutex<Vec<Correction>>,
    detector: Mutex<Option<Arc<Detector>>>,
}

pub type SharedXray = Arc<XrayState>;

fn state<R: Runtime>(app: &AppHandle<R>) -> SharedXray {
    app.state::<SharedXray>().inner().clone()
}

fn install_dir<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    std::env::var_os(crate::dictionary::DATA_DIR_ENV)
        .map(PathBuf::from)
        .or_else(|| app.path().app_data_dir().ok())
        .ok_or_else(|| "Sem pasta de dados do app.".into())
}

fn load_corrections(path: &Path) -> Vec<Correction> {
    fs::read_to_string(path)
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

fn save_corrections(path: &Path, list: &[Correction]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn corrections_path<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|d| d.join(CORRECTIONS_FILE))
        .map_err(|e| e.to_string())
}

/// Lê as correções salvas.
pub fn init<R: Runtime>(app: &AppHandle<R>) {
    if let Ok(path) = corrections_path(app) {
        *state(app).corrections.lock().unwrap() = load_corrections(&path);
    }
}

fn status<R: Runtime>(app: &AppHandle<R>) -> XrayStatus {
    let st = state(app);
    let dirs = crate::dictionary::data_dirs(app);
    XrayStatus {
        packages: install::LANGUAGES
            .iter()
            .map(|l| Package {
                language: *l,
                installed: install::find(&dirs, *l).is_some(),
                download_mb: (install::download_size(*l) / 1_000_000) as u32,
                disk_mb: install::DISK_MB,
            })
            .collect(),
        installing: st.installing.lock().unwrap().clone(),
        install_error: st.install_error.lock().unwrap().clone(),
    }
}

fn emit_status<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit(STATUS_EVENT, status(app));
}

#[tauri::command]
pub fn xray_status(app: AppHandle) -> XrayStatus {
    status(&app)
}

/// Baixa o pacote de um idioma numa thread; o progresso chega pelo evento
/// `xray-status`.
#[tauri::command]
pub fn xray_install(app: AppHandle, language: Lang) -> Result<(), String> {
    let dir = install_dir(&app)?;
    let st = state(&app);
    {
        let mut installing = st.installing.lock().unwrap();
        if installing.is_some() {
            return Err("Já há um download em andamento.".into());
        }
        *installing = Some(Installing {
            language,
            done: 0,
            total: install::download_size(language),
        });
    }
    st.cancel.store(false, Ordering::Relaxed);
    *st.install_error.lock().unwrap() = None;
    emit_status(&app);
    std::thread::spawn(move || {
        let st = state(&app);
        let mut last = Instant::now();
        let mut report = |done: u64| {
            if last.elapsed() < Duration::from_millis(200) {
                return;
            }
            last = Instant::now();
            if let Some(i) = st.installing.lock().unwrap().as_mut() {
                i.done = done;
            }
            emit_status(&app);
        };
        let result = install::install(&dir, language, &mut report, &st.cancel);
        if let Err(e) = result
            && e != syntax_core::pack::CANCELLED
        {
            eprintln!("raio-x: instalação: {e}");
            *st.install_error.lock().unwrap() = Some(e);
        }
        *st.installing.lock().unwrap() = None;
        emit_status(&app);
    });
    Ok(())
}

#[tauri::command]
pub fn xray_cancel_install(app: AppHandle) {
    state(&app).cancel.store(true, Ordering::Relaxed);
}

/// Apaga o pacote de um idioma da pasta de dados do app.
#[tauri::command]
pub fn xray_uninstall(app: AppHandle, language: Lang) -> Result<(), String> {
    state(&app).loaded.lock().unwrap().remove(&language);
    let result = install::uninstall(&install_dir(&app)?, language);
    emit_status(&app);
    result
}

/// Uma frase do texto e o idioma em que vai ser analisada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Piece {
    pub offset: usize,
    pub length: usize,
    pub language: Lang,
}

/// Divide o texto em frases. Sem `language`, detecta o idioma de cada uma;
/// a frase sem idioma claro fica com o da anterior.
fn split(text: &str, language: Option<Lang>, detector: &Detector) -> Vec<Piece> {
    let options = lang_detect::Options {
        guess_when_alone: true,
        ..Default::default()
    };
    let spans = detector.spans(text, &options);
    let mut last = spans
        .iter()
        .find_map(|s| s.language)
        .unwrap_or(install::LANGUAGES[0]);
    spans
        .into_iter()
        .map(|s| {
            last = s.language.unwrap_or(last);
            Piece {
                offset: s.offset,
                length: s.length,
                language: language.unwrap_or(last),
            }
        })
        .collect()
}

#[tauri::command]
pub async fn xray_split(
    app: AppHandle,
    text: String,
    language: Option<Lang>,
) -> Result<Vec<Piece>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let detector = state(&app)
            .detector
            .lock()
            .unwrap()
            .get_or_insert_with(|| Arc::new(Detector::new(&install::LANGUAGES)))
            .clone();
        split(&text, language, &detector)
    })
    .await
    .map_err(|e| e.to_string())
}

/// O modelo do idioma, carregado agora se preciso.
fn network<R: Runtime>(app: &AppHandle<R>, lang: Lang) -> Result<Arc<Network>, String> {
    let st = state(app);
    let mut loaded = st.loaded.lock().unwrap();
    if let Some(l) = loaded.get_mut(&lang) {
        l.last_use = Instant::now();
        return Ok(l.network.clone());
    }
    let files = install::find(&crate::dictionary::data_dirs(app), lang).ok_or_else(|| {
        format!(
            "O pacote do Raio-X para {} não está instalado.",
            lang.name_pt().to_lowercase()
        )
    })?;
    let network = Arc::new(Network::open(&files.model, &files.pieces)?);
    let first = loaded.is_empty();
    loaded.insert(
        lang,
        Loaded {
            network: network.clone(),
            last_use: Instant::now(),
        },
    );
    drop(loaded);
    if first {
        // Uma thread só, que acaba quando não sobra nenhum modelo.
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(IDLE / 5);
                let mut loaded = st.loaded.lock().unwrap();
                loaded.retain(|_, l| l.last_use.elapsed() < IDLE);
                if loaded.is_empty() {
                    return;
                }
            }
        });
    }
    Ok(network)
}

/// O que o dicionário de português diz que a forma pode ser. Vale só a
/// conjugação completa: a tabela de flexões guarda uma leitura por forma, e
/// "fala" tem duas.
fn verb_readings(dict: &Dictionary, form: &str, lemma: &str) -> Vec<Reading> {
    if !dict.has_conjugation() {
        return Vec::new();
    }
    let mut lemmas = vec![lemma.to_string()];
    if let Ok(found) = dict.lookup(form)
        && found.corrected.is_none()
    {
        for i in found.inflections {
            if i.pos == "verb" && !lemmas.contains(&i.lemma) {
                lemmas.push(i.lemma);
            }
        }
    }
    let mut readings = Vec::new();
    for lemma in lemmas {
        let Ok(Some(conjugation)) = dict.conjugation(&lemma) else {
            continue;
        };
        readings.extend(
            conjugation
                .forms
                .into_iter()
                .filter(|f| f.form.to_lowercase() == form)
                .map(|f| Reading {
                    lemma: lemma.clone(),
                    tags: f.tags,
                }),
        );
    }
    readings
}

fn check_verbs(dict: &Dictionary, analyses: &mut [syntax_core::Analysis]) {
    for a in analyses {
        for (w, p) in a.words.iter().zip(&mut a.parsed) {
            if matches!(p.upos.as_str(), "VERB" | "AUX") {
                let readings = verb_readings(dict, &w.form.to_lowercase(), &p.lemma);
                verbs::correct(p, &readings);
            }
        }
    }
}

/// Analisa as frases em paralelo; a resposta segue a ordem delas.
#[tauri::command]
pub async fn xray_analyze(
    app: AppHandle,
    language: Lang,
    sentences: Vec<String>,
) -> Result<Vec<school::Sentence>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let network = network(&app, language)?;
        let mut analyses =
            in_parallel(&sentences, |s| syntax_core::analyze(&network, s, language))?;
        if language == Lang::Pt {
            crate::dictionary::with_library_blocking(&app, |lib| {
                if let Some(dict) = lib.get(Language::Pt) {
                    check_verbs(dict, &mut analyses);
                }
            });
        }
        let corrections = state(&app).corrections.lock().unwrap().clone();
        Ok(sentences
            .iter()
            .zip(&analyses)
            .map(|(text, analysis)| {
                let mut out = school::explain(text, analysis, language);
                apply_corrections(&mut out, text, language, &corrections);
                out
            })
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Aplica `f` a cada item em algumas threads, mantendo a ordem.
fn in_parallel<T: Sync, U: Send>(
    items: &[T],
    f: impl Fn(&T) -> Result<U, String> + Sync,
) -> Result<Vec<U>, String> {
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(MAX_THREADS)
        .min(items.len());
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::with_capacity(items.len()));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while let Some((i, item)) = {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    items.get(i).map(|item| (i, item))
                } {
                    let result = f(item);
                    done.lock().unwrap().push((i, result));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap();
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, r)| r).collect()
}

/// Guarda (ou desfaz, sem classe nem função) a correção de uma palavra.
#[tauri::command]
pub fn xray_correct(app: AppHandle, correction: Correction) -> Result<(), String> {
    let st = state(&app);
    let mut list = st.corrections.lock().unwrap();
    let mut next = list.clone();
    put_correction(&mut next, correction);
    save_corrections(&corrections_path(&app)?, &next)?;
    *list = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn correction(offset: usize, function: Option<Function>) -> Correction {
        Correction {
            language: Lang::Pt,
            sentence: "Choveu ontem.".into(),
            offset,
            part: 0,
            class: None,
            function,
        }
    }

    #[test]
    fn a_new_correction_replaces_the_old_and_an_empty_one_removes_it() {
        let mut list = Vec::new();
        put_correction(&mut list, correction(0, Some(Function::Subject)));
        put_correction(&mut list, correction(7, Some(Function::Vocative)));
        put_correction(&mut list, correction(0, Some(Function::Verb)));
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].function, Some(Function::Verb));
        put_correction(&mut list, correction(0, None));
        assert_eq!(list, [correction(7, Some(Function::Vocative))]);
    }

    #[test]
    fn corrections_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("raio-x-json-{}", std::process::id()));
        let path = dir.join(CORRECTIONS_FILE);
        assert!(load_corrections(&path).is_empty());
        let list = vec![correction(7, Some(Function::Vocative))];
        save_corrections(&path, &list).unwrap();
        assert_eq!(load_corrections(&path), list);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sentences_get_a_language_even_when_it_is_not_clear() {
        let detector = Detector::new(&install::LANGUAGES);
        let text = "O menino comprou um livro novo para a irmã. The weather was very nice yesterday afternoon.";
        let pieces = split(text, None, &detector);
        let languages: Vec<Lang> = pieces.iter().map(|p| p.language).collect();
        assert_eq!(languages, [Lang::Pt, Lang::En]);
        assert!(
            split(text, Some(Lang::En), &detector)
                .iter()
                .all(|p| p.language == Lang::En)
        );
        assert_eq!(split("123", None, &detector).len(), 1);
    }

    #[test]
    fn parallel_work_keeps_the_order_and_reports_errors() {
        let items: Vec<usize> = (0..50).collect();
        let doubled = in_parallel(&items, |n| Ok(n * 2)).unwrap();
        assert_eq!(doubled, items.iter().map(|n| n * 2).collect::<Vec<_>>());
        assert!(in_parallel(&items, |n| if *n == 7 { Err("x".into()) } else { Ok(()) }).is_err());
        assert!(in_parallel(&[] as &[usize], |_| Ok(())).unwrap().is_empty());
    }

    #[test]
    fn verbs_are_checked_against_the_full_conjugation() {
        let dir = std::env::temp_dir().join(format!("raio-x-verbos-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("pt.sqlite");
        let _ = fs::remove_file(&path);
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(dict_core::schema::SCHEMA_SQL).unwrap();
        conn.execute_batch(
            r#"INSERT INTO meta (key, value) VALUES ('schema_version', '1'), ('language', 'pt');
            CREATE TABLE IF NOT EXISTS verb_forms (lemma TEXT, position INTEGER, form TEXT, tags TEXT);
            INSERT INTO forms (form_key, form, lemma, pos) VALUES ('chova', 'chova', 'chover', 'verb');
            INSERT INTO verb_forms (lemma, position, form, tags) VALUES
              ('dar', 0, 'dei', '["first-person","singular","indicative","past"]'),
              ('chover', 0, 'chova', '["third-person","singular","subjunctive","present"]');"#,
        )
        .unwrap();
        conn.execute(
            "UPDATE meta SET value = ?1 WHERE key = 'schema_version'",
            [dict_core::schema::SCHEMA_VERSION.to_string()],
        )
        .unwrap();
        drop(conn);
        let dict = Dictionary::open(&path).unwrap();
        assert_eq!(verb_readings(&dict, "dei", "dar").len(), 1);
        // O modelo inventou o lema: o dicionário o acha pela forma.
        assert_eq!(verb_readings(&dict, "chova", "chovar")[0].lemma, "chover");
        assert!(verb_readings(&dict, "xyz", "xyzar").is_empty());
        drop(dict);
        fs::remove_dir_all(&dir).unwrap();
    }
}
