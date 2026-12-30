//! Corretor de texto (função 3): pacote opcional do LanguageTool, servidor
//! local em segundo plano e os comandos da aba Corrigir e do atalho.
//!
//! O pacote fica em `languagetool/` numa das pastas de dados (veja
//! [`crate::dictionary::data_dirs`]); o botão "Baixar" da aba Corrigir o
//! instala na pasta de dados do app. O dicionário pessoal e as regras
//! desligadas ficam em `grammar.json`, na mesma pasta.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use dict_core::Library;
use grammar_core::{CheckRequest, CheckResult, Install, LanguageInfo, Progress, Server};
use lang_detect::{Detector, Lang};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::SettingsState;

/// Evento mandado às janelas quando o estado do corretor muda.
pub const STATUS_EVENT: &str = "grammar-status";
/// Evento do dicionário pessoal e das regras desligadas.
pub const PERSONAL_EVENT: &str = "grammar-personal-changed";
pub const PERSONAL_FILE: &str = "grammar.json";

/// Tempo máximo para o servidor ficar pronto (a primeira vez, com o disco
/// frio, pode levar uns 20 s em máquinas lentas).
const START_TIMEOUT: Duration = Duration::from_secs(120);

/// Fase do corretor.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Phase {
    /// Pacote não instalado.
    Missing,
    /// Instalado, servidor ainda não aberto.
    Stopped,
    Starting,
    Ready,
    Failed {
        error: String,
    },
    Installing {
        progress: Option<Progress>,
    },
}

/// Estado mostrado na interface.
#[derive(Debug, Clone, Serialize)]
pub struct GrammarStatus {
    #[serde(flatten)]
    pub phase: Phase,
    pub install: Option<Install>,
    /// Idiomas que o servidor conhece (vazio até ele abrir).
    pub languages: Vec<LanguageInfo>,
    /// Pasta onde o botão "Baixar" instala.
    pub install_dir: Option<String>,
    pub download_mb: u32,
    pub start_ms: Option<u64>,
    /// Erro da última instalação.
    pub install_error: Option<String>,
}

struct Inner {
    phase: Phase,
    server: Option<Arc<Server>>,
    install: Option<Install>,
    languages: Vec<LanguageInfo>,
    start_ms: Option<u64>,
    install_error: Option<String>,
}

pub struct GrammarState {
    inner: Mutex<Inner>,
    changed: Condvar,
    cancel_install: AtomicBool,
    personal: Mutex<Personal>,
    /// Detector de idioma dos idiomas ligados (refeito quando a lista muda).
    detector: Mutex<Option<Arc<Detector>>>,
}

pub type SharedGrammar = Arc<GrammarState>;

impl Default for GrammarState {
    fn default() -> Self {
        GrammarState {
            inner: Mutex::new(Inner {
                phase: Phase::Missing,
                server: None,
                install: None,
                languages: Vec::new(),
                start_ms: None,
                install_error: None,
            }),
            changed: Condvar::new(),
            cancel_install: AtomicBool::new(false),
            personal: Mutex::new(Personal::default()),
            detector: Mutex::new(None),
        }
    }
}

/// Dicionário pessoal (palavras que o corretor não marca) e regras desligadas.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Personal {
    pub words: Vec<String>,
    pub disabled_rules: Vec<DisabledRule>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisabledRule {
    pub id: String,
    /// Descrição, para a lista nas configurações.
    pub description: String,
}

impl Personal {
    /// Põe a palavra (sem repetir, ignorando a caixa). Devolve se mudou.
    pub fn add_word(&mut self, word: &str) -> bool {
        let word = word.trim();
        let key = grammar_core::word_key(word);
        if key.is_empty() || self.words.iter().any(|w| grammar_core::word_key(w) == key) {
            return false;
        }
        self.words.push(word.to_string());
        self.words.sort_by_key(|w| grammar_core::word_key(w));
        true
    }

    pub fn remove_word(&mut self, word: &str) -> bool {
        let key = grammar_core::word_key(word);
        let before = self.words.len();
        self.words.retain(|w| grammar_core::word_key(w) != key);
        self.words.len() != before
    }

    pub fn set_rule(&mut self, rule: DisabledRule, disabled: bool) -> bool {
        let pos = self.disabled_rules.iter().position(|r| r.id == rule.id);
        match (pos, disabled) {
            (None, true) => {
                self.disabled_rules.push(rule);
                true
            }
            (Some(i), false) => {
                self.disabled_rules.remove(i);
                true
            }
            _ => false,
        }
    }

    fn word_keys(&self) -> HashSet<String> {
        self.words
            .iter()
            .map(|w| grammar_core::word_key(w))
            .collect()
    }
}

fn load_personal(path: &Path) -> Personal {
    fs::read_to_string(path)
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

fn save_personal(path: &Path, value: &Personal) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn personal_path<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join(PERSONAL_FILE))
}

fn state<R: Runtime>(app: &AppHandle<R>) -> SharedGrammar {
    app.state::<SharedGrammar>().inner().clone()
}

fn install_dir<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    // `DICIONARIO_DATA_DIR`, se definida, senão a pasta de dados do app.
    std::env::var_os(crate::dictionary::DATA_DIR_ENV)
        .map(PathBuf::from)
        .or_else(|| app.path().app_data_dir().ok())
}

fn status_of<R: Runtime>(app: &AppHandle<R>, inner: &Inner) -> GrammarStatus {
    GrammarStatus {
        phase: inner.phase.clone(),
        install: inner.install.clone(),
        languages: inner.languages.clone(),
        install_dir: install_dir(app).map(|d| {
            d.join(grammar_core::install::DIR_NAME)
                .display()
                .to_string()
        }),
        download_mb: grammar_core::install::LT_APPROX_MB + grammar_core::install::JAVA_APPROX_MB,
        start_ms: inner.start_ms,
        install_error: inner.install_error.clone(),
    }
}

fn set_phase<R: Runtime>(app: &AppHandle<R>, st: &GrammarState, f: impl FnOnce(&mut Inner)) {
    let status = {
        let mut inner = st.inner.lock().unwrap();
        f(&mut inner);
        status_of(app, &inner)
    };
    st.changed.notify_all();
    let _ = app.emit(STATUS_EVENT, status);
}

/// Procura o pacote e, se pedido nas configurações, abre o servidor.
pub fn init<R: Runtime>(app: &AppHandle<R>, start_now: bool) {
    let st = state(app);
    if let Some(path) = personal_path(app) {
        *st.personal.lock().unwrap() = load_personal(&path);
    }
    rescan(app);
    if start_now {
        start(app);
    }
}

/// Procura o pacote de novo (depois de instalar ou apagar).
fn rescan<R: Runtime>(app: &AppHandle<R>) {
    let st = state(app);
    let found = grammar_core::find_install(&crate::dictionary::data_dirs(app));
    set_phase(app, &st, |inner| {
        let busy = matches!(
            inner.phase,
            Phase::Installing { .. } | Phase::Starting | Phase::Ready
        );
        inner.install = found.clone();
        if !busy {
            inner.phase = if found.is_some() {
                Phase::Stopped
            } else {
                Phase::Missing
            };
        }
    });
}

/// Abre o servidor numa thread, se estiver instalado e parado.
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    let st = state(app);
    let install = {
        let mut inner = st.inner.lock().unwrap();
        let can_start = matches!(inner.phase, Phase::Stopped | Phase::Failed { .. });
        match (&inner.install, can_start) {
            (Some(install), true) => {
                let install = install.clone();
                inner.phase = Phase::Starting;
                install
            }
            _ => return,
        }
    };
    set_phase(app, &st, |_| {});
    let app = app.clone();
    std::thread::spawn(move || {
        let st = state(&app);
        let begin = Instant::now();
        let log = install.root.join("server.log");
        let result = Server::spawn(
            &install,
            grammar_core::server::DEFAULT_MAX_MEMORY_MB,
            Some(&log),
        )
        .and_then(|server| {
            server.wait_ready(START_TIMEOUT)?;
            let languages = server.languages().unwrap_or_default();
            Ok((server, languages))
        });
        match result {
            Ok((server, languages)) => {
                let server = Arc::new(server);
                // Aquecimento: a primeira checagem de cada idioma carrega as regras.
                for (text, lang) in [
                    ("Olá, tudo bem?", "pt-BR"),
                    ("Hello, how are you?", "en-US"),
                ] {
                    let _ = server.check(&CheckRequest {
                        text: text.into(),
                        language: Some(lang.into()),
                        ..Default::default()
                    });
                }
                let ms = begin.elapsed().as_millis() as u64;
                set_phase(&app, &st, |inner| {
                    inner.server = Some(server);
                    inner.languages = languages;
                    inner.start_ms = Some(ms);
                    inner.phase = Phase::Ready;
                });
            }
            Err(error) => {
                eprintln!("corretor: {error}");
                set_phase(&app, &st, |inner| inner.phase = Phase::Failed { error });
            }
        }
    });
}

/// Fecha o servidor (ao sair do app ou antes de reinstalar).
pub fn stop<R: Runtime>(app: &AppHandle<R>) {
    let st = state(app);
    let server = st.inner.lock().unwrap().server.take();
    if let Some(server) = server {
        server.stop();
    }
    set_phase(app, &st, |inner| {
        if matches!(inner.phase, Phase::Ready) {
            inner.phase = Phase::Stopped;
        }
    });
}

/// Espera o servidor ficar pronto, abrindo-o se preciso.
fn ready_server<R: Runtime>(app: &AppHandle<R>) -> Result<Arc<Server>, String> {
    {
        // Servidor fechado por fora (ou travou): abre de novo.
        let st = state(app);
        let mut inner = st.inner.lock().unwrap();
        if let Some(server) = &inner.server
            && !server.is_running()
        {
            inner.server = None;
            inner.phase = Phase::Stopped;
        }
    }
    start(app);
    let st = state(app);
    let inner = st.inner.lock().unwrap();
    let (inner, _) = st
        .changed
        .wait_timeout_while(inner, START_TIMEOUT + Duration::from_secs(5), |i| {
            matches!(i.phase, Phase::Starting)
        })
        .unwrap();
    match (&inner.phase, &inner.server) {
        (Phase::Ready, Some(server)) => Ok(server.clone()),
        (Phase::Missing, _) => Err(NOT_INSTALLED.into()),
        (Phase::Installing { .. }, _) => Err("O corretor ainda está sendo instalado.".into()),
        (Phase::Failed { error }, _) => Err(format!("O corretor não abriu: {error}")),
        _ => Err("O corretor não abriu a tempo.".into()),
    }
}

pub const NOT_INSTALLED: &str = "O corretor não está instalado. Baixe o pacote na aba Corrigir.";

/// Resposta de `grammar_check`.
#[derive(Debug, Serialize)]
pub struct CheckResponse {
    #[serde(flatten)]
    pub result: CheckResult,
    pub elapsed_ms: u64,
}

/// Monta o pedido com as opções do usuário.
pub fn request(
    text: String,
    language: Option<String>,
    settings: &crate::settings::GrammarSettings,
    personal: &Personal,
) -> CheckRequest {
    CheckRequest {
        text,
        language: language.filter(|l| !l.is_empty() && l != "auto"),
        preferred_variants: vec![
            settings.portuguese_variant.clone(),
            settings.english_variant.clone(),
        ],
        mother_tongue: Some(settings.portuguese_variant.clone()),
        picky: settings.picky,
        disabled_rules: personal
            .disabled_rules
            .iter()
            .map(|r| r.id.clone())
            .collect(),
    }
}

/// Detector dos idiomas pedidos, reaproveitado entre as verificações.
fn detector_for(st: &GrammarState, languages: &[Lang]) -> Arc<Detector> {
    let mut slot = st.detector.lock().unwrap();
    if let Some(d) = slot.as_ref()
        && d.languages() == Detector::normalize(languages).as_slice()
    {
        return d.clone();
    }
    let d = Arc::new(Detector::new(languages));
    *slot = Some(d.clone());
    d
}

/// Uma palavra marcada como erro de ortografia em `lang` é de outro idioma
/// ligado: está no dicionário dele e não é só um acento faltando no idioma
/// do texto ("nao" continua erro, mesmo que exista em outro idioma).
pub fn is_foreign_word(lib: &Library, word: &str, lang: Lang, enabled: &[Lang]) -> bool {
    let key = dict_core::lookup_key(word);
    if key.chars().count() < 2 {
        return false;
    }
    let dict = |l: Lang| dict_core::Language::from_code(l.code()).and_then(|l| lib.get(l));
    if let Some(own) = dict(lang)
        && !own.index().same_without_accents(&key).is_empty()
    {
        return false;
    }
    enabled
        .iter()
        .filter(|l| **l != lang)
        .filter_map(|l| dict(*l))
        .any(|d| d.index().contains(&key))
}

/// Verifica um texto. Sem `language` (ou com `"auto"`), detecta o idioma de
/// cada frase entre os ligados nas Configurações e verifica cada trecho no
/// seu idioma; frases curtas demais para saber o idioma, sem frases vizinhas
/// que deem o contexto, recebem o idioma mais provável (o usuário pediu a
/// verificação). Nos dois casos, palavras de outro idioma ligado que estão
/// no dicionário dele não contam como erro de ortografia.
#[tauri::command]
pub async fn grammar_check(
    app: AppHandle,
    text: String,
    language: Option<String>,
) -> Result<CheckResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let explicit = language.filter(|l| !l.is_empty() && l != "auto");
        check_blocking(&app, text, explicit, true)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Verificação, fora da thread da interface (usada pelo comando acima e pelo
/// corretor no PC inteiro). `explicit`: variante escolhida; sem ela, detecta
/// o idioma de cada frase. `guess_when_alone`: palpite para um texto curto
/// sem contexto (só nas verificações pedidas pelo usuário).
pub fn check_blocking<R: Runtime>(
    app: &AppHandle<R>,
    text: String,
    explicit: Option<String>,
    guess_when_alone: bool,
) -> Result<CheckResponse, String> {
    let settings = app
        .state::<SettingsState>()
        .current
        .lock()
        .unwrap()
        .grammar
        .clone();
    let st = state(app);
    let personal = st.personal.lock().unwrap().clone();
    let languages = settings.detect_languages();
    let server = ready_server(app)?;
    let begin = Instant::now();
    let check = |text: String, code: String| {
        let request = request(text, Some(code), &settings, &personal);
        let result = server.check(&request)?;
        Ok::<_, String>(grammar_core::add_unaccented(
            result,
            &request.text,
            &request.disabled_rules,
        ))
    };
    let result = match explicit {
        Some(code) => check(text, code)?,
        None => {
            let detector = detector_for(&st, &languages);
            let options = lang_detect::Options {
                guess_when_alone,
                ..Default::default()
            };
            grammar_core::check_by_sentence(
                &text,
                &detector,
                &options,
                |l| settings.variant(l),
                |part, code| check(part.to_string(), code.to_string()),
            )?
        }
    };
    let result = grammar_core::without_personal_words(result, &personal.word_keys());
    let result = crate::dictionary::with_library_blocking(app, |lib| {
        grammar_core::without_foreign_words(result, |word, lang| {
            is_foreign_word(lib, word, lang, &languages)
        })
    });
    Ok(CheckResponse {
        result,
        elapsed_ms: begin.elapsed().as_millis() as u64,
    })
}

#[tauri::command]
pub fn grammar_status(app: AppHandle) -> GrammarStatus {
    let st = state(&app);
    let inner = st.inner.lock().unwrap();
    status_of(&app, &inner)
}

/// Abre o servidor agora (se estiver parado ou falhou).
#[tauri::command]
pub fn grammar_start(app: AppHandle) {
    rescan(&app);
    start(&app);
}

/// Baixa e instala o pacote numa thread; o progresso chega pelo evento
/// `grammar-status`.
#[tauri::command]
pub fn grammar_install(app: AppHandle) -> Result<(), String> {
    let dir = install_dir(&app).ok_or("Sem pasta de dados do app.")?;
    let st = state(&app);
    {
        let inner = st.inner.lock().unwrap();
        if matches!(inner.phase, Phase::Installing { .. } | Phase::Starting) {
            return Err("O corretor está ocupado; tente de novo em alguns segundos.".into());
        }
    }
    stop(&app);
    st.cancel_install.store(false, Ordering::Relaxed);
    set_phase(&app, &st, |inner| {
        inner.phase = Phase::Installing { progress: None };
        inner.install_error = None;
    });
    std::thread::spawn(move || {
        let st = state(&app);
        let mut last = Instant::now() - Duration::from_secs(1);
        let mut report = |p: Progress| {
            // No máximo ~5 atualizações por segundo para a interface.
            if last.elapsed() < Duration::from_millis(200) && p.total.is_some_and(|t| p.done < t) {
                return;
            }
            last = Instant::now();
            set_phase(&app, &st, |inner| {
                inner.phase = Phase::Installing { progress: Some(p) };
            });
        };
        let result = grammar_core::install::install(
            &dir,
            grammar_core::InstallOptions::default(),
            &mut report,
            &st.cancel_install,
        );
        let error = result.err();
        if let Some(e) = &error {
            eprintln!("corretor: instalação: {e}");
        }
        set_phase(&app, &st, |inner| {
            inner.phase = Phase::Missing;
            inner.install_error = error.clone();
        });
        rescan(&app);
        if error.is_none() {
            start(&app);
        }
    });
    Ok(())
}

#[tauri::command]
pub fn grammar_cancel_install(app: AppHandle) {
    state(&app).cancel_install.store(true, Ordering::Relaxed);
}

/// Fecha o servidor e apaga o pacote da pasta de dados do app.
#[tauri::command]
pub fn grammar_uninstall(app: AppHandle) -> Result<(), String> {
    let dir = install_dir(&app).ok_or("Sem pasta de dados do app.")?;
    stop(&app);
    let result = grammar_core::install::uninstall(&dir);
    {
        let st = state(&app);
        let mut inner = st.inner.lock().unwrap();
        inner.phase = Phase::Missing;
        inner.languages.clear();
    }
    rescan(&app);
    result
}

fn update_personal(
    app: &AppHandle,
    f: impl FnOnce(&mut Personal) -> bool,
) -> Result<Personal, String> {
    let st = state(app);
    let (changed, snapshot) = {
        let mut personal = st.personal.lock().unwrap();
        let changed = f(&mut personal);
        (changed, personal.clone())
    };
    if changed {
        if let Some(path) = personal_path(app) {
            save_personal(&path, &snapshot)?;
        }
        let _ = app.emit(PERSONAL_EVENT, &snapshot);
    }
    Ok(snapshot)
}

#[tauri::command]
pub fn grammar_personal(app: AppHandle) -> Personal {
    state(&app).personal.lock().unwrap().clone()
}

/// Põe ou tira uma palavra do dicionário pessoal.
#[tauri::command]
pub fn grammar_set_word(app: AppHandle, word: String, on: bool) -> Result<Personal, String> {
    update_personal(&app, |p| {
        if on {
            p.add_word(&word)
        } else {
            p.remove_word(&word)
        }
    })
}

/// Desliga ou religa uma regra do LanguageTool.
#[tauri::command]
pub fn grammar_set_rule(
    app: AppHandle,
    id: String,
    description: String,
    disabled: bool,
) -> Result<Personal, String> {
    update_personal(&app, |p| {
        p.set_rule(DisabledRule { id, description }, disabled)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::GrammarSettings;

    #[test]
    fn personal_words_ignore_case_and_stay_sorted() {
        let mut p = Personal::default();
        assert!(p.add_word("Tauri"));
        assert!(!p.add_word(" tauri "));
        assert!(p.add_word("Svelte"));
        assert!(!p.add_word("  "));
        assert_eq!(p.words, ["Svelte", "Tauri"]);
        assert!(p.remove_word("TAURI"));
        assert!(!p.remove_word("tauri"));
        assert_eq!(p.words, ["Svelte"]);
    }

    #[test]
    fn rules_toggle() {
        let mut p = Personal::default();
        let rule = || DisabledRule {
            id: "PHRASE_REPETITION".into(),
            description: "Repetição".into(),
        };
        assert!(p.set_rule(rule(), true));
        assert!(!p.set_rule(rule(), true));
        assert_eq!(p.disabled_rules.len(), 1);
        assert!(p.set_rule(rule(), false));
        assert!(p.disabled_rules.is_empty());
    }

    #[test]
    fn request_uses_settings_and_disabled_rules() {
        let mut personal = Personal::default();
        personal.set_rule(
            DisabledRule {
                id: "X".into(),
                description: String::new(),
            },
            true,
        );
        let settings = GrammarSettings::default();
        let req = request("oi".into(), Some("auto".into()), &settings, &personal);
        assert_eq!(req.language, None);
        assert_eq!(req.preferred_variants, ["pt-BR", "en-US"]);
        assert_eq!(req.mother_tongue.as_deref(), Some("pt-BR"));
        assert_eq!(req.disabled_rules, ["X"]);
        let req = request("hi".into(), Some("en-GB".into()), &settings, &personal);
        assert_eq!(req.language.as_deref(), Some("en-GB"));
    }

    #[test]
    fn personal_file_round_trips() {
        let dir = std::env::temp_dir().join(format!("dicionario-grammar-{}", std::process::id()));
        let path = dir.join(PERSONAL_FILE);
        let mut p = Personal::default();
        p.add_word("Tauri");
        save_personal(&path, &p).unwrap();
        assert_eq!(load_personal(&path), p);
        fs::write(&path, "{ quebrado").unwrap();
        assert_eq!(load_personal(&path), Personal::default());
        let _ = fs::remove_dir_all(&dir);
    }

    /// Pacote de dicionário mínimo com estas palavras (verbetes) e flexões.
    fn tiny_pack(dir: &Path, lang: &str, words: &[&str], forms: &[&str]) -> dict_core::Dictionary {
        let path = dir.join(format!("{lang}.sqlite"));
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(dict_core::schema::SCHEMA_SQL).unwrap();
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('schema_version', ?1), ('language', ?2)",
            [
                dict_core::schema::SCHEMA_VERSION.to_string(),
                lang.to_string(),
            ],
        )
        .unwrap();
        for w in words {
            conn.execute(
                "INSERT INTO entries (word, word_key, pos) VALUES (?1, ?2, 'noun')",
                [*w, &dict_core::lookup_key(w)],
            )
            .unwrap();
        }
        for f in forms {
            conn.execute(
                "INSERT INTO forms (form_key, form, lemma, pos) VALUES (?1, ?1, 'x', 'verb')",
                [*f],
            )
            .unwrap();
        }
        drop(conn);
        dict_core::Dictionary::open(&path).unwrap()
    }

    #[test]
    fn foreign_words_come_from_the_other_dictionaries() {
        let dir = std::env::temp_dir().join(format!("dicionario-foreign-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let lib = Library::new(vec![
            tiny_pack(&dir, "pt", &["não", "mercado", "saudade"], &["valeu"]),
            tiny_pack(&dir, "en", &["deploy", "feature", "nao", "a"], &[]),
        ]);
        let both = [Lang::Pt, Lang::En];
        // Palavra inglesa num texto em português, e o contrário (flexão).
        assert!(is_foreign_word(&lib, "deploy", Lang::Pt, &both));
        assert!(is_foreign_word(&lib, "Feature", Lang::Pt, &both));
        assert!(is_foreign_word(&lib, "Valeu", Lang::En, &both));
        assert!(is_foreign_word(&lib, "saudade", Lang::En, &both));
        // Erro de verdade: não está em nenhum dicionário.
        assert!(!is_foreign_word(&lib, "mercadu", Lang::Pt, &both));
        // Só falta o acento: continua erro, mesmo existindo em inglês.
        assert!(!is_foreign_word(&lib, "nao", Lang::Pt, &both));
        // Uma letra só não conta.
        assert!(!is_foreign_word(&lib, "a", Lang::Pt, &both));
        // Inglês desligado: "deploy" continua erro.
        assert!(!is_foreign_word(&lib, "deploy", Lang::Pt, &[Lang::Pt]));
        drop(lib);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detector_is_reused_until_the_languages_change() {
        let st = GrammarState::default();
        let a = detector_for(&st, &[Lang::Pt, Lang::En]);
        let b = detector_for(&st, &[Lang::En, Lang::Pt]);
        assert!(Arc::ptr_eq(&a, &b));
        let c = detector_for(&st, &[Lang::Pt, Lang::Es]);
        assert!(!Arc::ptr_eq(&a, &c));
        assert_eq!(c.languages(), [Lang::Pt, Lang::Es]);
    }

    #[test]
    fn phase_serializes_with_state_tag() {
        let json = serde_json::to_string(&Phase::Failed { error: "x".into() }).unwrap();
        assert_eq!(json, r#"{"state":"failed","error":"x"}"#);
        let json = serde_json::to_string(&Phase::Ready).unwrap();
        assert_eq!(json, r#"{"state":"ready"}"#);
    }
}
