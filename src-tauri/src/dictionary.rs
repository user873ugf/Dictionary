//! Busca nos dicionários: abre os pacotes numa thread ao iniciar o app e
//! atende os comandos `lookup`, `complete_word` e `search_definitions`
//! (fase 3) e `translate_word`, o dicionário bilíngue (fase 4).
//!
//! Os pacotes (`en.sqlite`, `pt.sqlite`, `en-pt.sqlite`) são procurados, nesta ordem, em:
//! 1. `DICIONARIO_DATA_DIR`, se definida;
//! 2. a pasta de dados do app (`%APPDATA%\io.github.user873ugf.dicionario`
//!    no Windows);
//! 3. em modo de desenvolvimento, a pasta `data/` do repositório, onde o
//!    `builder` grava.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use dict_core::{
    Bilingual, BilingualResult, Completion, Conjugation, Language, Library, LookupResult, TextHit,
};
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

/// Variável de ambiente que aponta outra pasta de pacotes.
pub const DATA_DIR_ENV: &str = "DICIONARIO_DATA_DIR";

struct Loaded {
    library: Library,
    bilingual: Vec<Bilingual>,
    status: Status,
}

/// Pacotes abertos (ou o que deu errado), para a interface.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub packs: Vec<PackInfo>,
    /// Pacotes bilíngues (`en-pt.sqlite`).
    pub bilingual: Vec<BilingualInfo>,
    pub errors: Vec<String>,
    /// Pastas onde os pacotes foram procurados, na ordem.
    pub searched: Vec<String>,
    pub load_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PackInfo {
    pub language: Language,
    pub path: String,
    pub words: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct BilingualInfo {
    pub source: Language,
    pub target: Language,
    pub path: String,
    pub entries: usize,
}

#[derive(Default)]
pub struct DictState {
    loaded: OnceLock<Loaded>,
}

pub type SharedDict = Arc<DictState>;

/// Pastas onde procurar os pacotes, na ordem de preferência.
pub fn data_dirs<R: Runtime>(app: &AppHandle<R>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os(DATA_DIR_ENV) {
        dirs.push(PathBuf::from(dir));
    }
    if let Ok(dir) = app.path().app_data_dir() {
        dirs.push(dir);
    }
    if cfg!(debug_assertions)
        && let Some(repo) = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent()
    {
        dirs.push(repo.join("data"));
    }
    dirs
}

/// Abre os pacotes numa thread (gerar o índice de palavras na primeira vez
/// leva alguns segundos); os comandos esperam a carga terminar.
pub fn start_loading<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<SharedDict>().inner().clone();
    let dirs = data_dirs(app);
    std::thread::spawn(move || {
        let start = Instant::now();
        let (library, errors) = Library::open_dirs(&dirs);
        let (bilingual, bi_errors) = Bilingual::open_dirs(&dirs);
        let status = Status {
            packs: library
                .dictionaries()
                .iter()
                .map(|d| PackInfo {
                    language: d.language(),
                    path: d.path().display().to_string(),
                    words: d.index().len(),
                })
                .collect(),
            bilingual: bilingual
                .iter()
                .map(|b| BilingualInfo {
                    source: b.pack().source,
                    target: b.pack().target,
                    path: b.path().display().to_string(),
                    entries: b.len(),
                })
                .collect(),
            errors: errors
                .iter()
                .map(|e| format!("{}: {}", e.path.display(), e.message))
                .chain(
                    bi_errors
                        .iter()
                        .map(|(path, e)| format!("{}: {e}", path.display())),
                )
                .collect(),
            searched: dirs.iter().map(|d| d.display().to_string()).collect(),
            load_ms: start.elapsed().as_millis() as u64,
        };
        for e in &status.errors {
            eprintln!("dicionário: {e}");
        }
        let _ = state.loaded.set(Loaded {
            library,
            bilingual,
            status,
        });
    });
}

impl DictState {
    fn wait(&self) -> &Loaded {
        self.loaded.wait()
    }
}

/// Roda `f` fora da thread principal, depois que os pacotes abriram.
async fn with_library<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&Library, &Status) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    with_loaded(app, move |loaded| f(&loaded.library, &loaded.status)).await
}

async fn with_loaded<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&Loaded) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let state = app.state::<SharedDict>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || f(state.wait()))
        .await
        .map_err(|e| e.to_string())?
}

/// Roda `f` com os pacotes monolíngues e bilíngues abertos, fora da thread
/// principal (os flashcards usam para montar o verso).
pub async fn with_packs<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&Library, &[dict_core::Bilingual]) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    with_loaded(app, move |loaded| f(&loaded.library, &loaded.bilingual)).await
}

/// Roda `f` com os pacotes monolíngues, esperando a carga terminar. Só
/// para código que já roda fora da thread principal (o corretor).
pub fn with_library_blocking<R: Runtime, T>(
    app: &AppHandle<R>,
    f: impl FnOnce(&Library) -> T,
) -> T {
    let state = app.state::<SharedDict>().inner().clone();
    f(&state.wait().library)
}

/// Idioma, lema e classe gramatical de uma palavra, para o histórico e as
/// Estatísticas. `None` se não há pacotes abertos (dá para tentar depois);
/// sem verbete, um `WordInfo` vazio.
pub async fn word_info(app: AppHandle, text: String) -> Option<history_core::WordInfo> {
    with_library(app, move |lib, _| {
        if lib.dictionaries().is_empty() {
            return Ok(None);
        }
        let results = lib.lookup(&text).map_err(|e| e.to_string())?;
        Ok(Some(pick_word_info(&results)))
    })
    .await
    .ok()
    .flatten()
}

/// O primeiro verbete completo; numa flexão ("went"), o lema e a classe dela.
fn pick_word_info(results: &[LookupResult]) -> history_core::WordInfo {
    for r in results {
        let Some(entry) = r
            .entries
            .iter()
            .find(|e| !e.is_form_of)
            .or(r.entries.first())
        else {
            continue;
        };
        let (lemma, pos) = match r.inflections.first() {
            Some(i) if entry.is_form_of => (i.lemma.clone(), i.pos.clone()),
            _ => (entry.word.clone(), entry.pos.clone()),
        };
        return history_core::WordInfo {
            lang: Some(r.language.code().to_string()),
            lemma: Some(lemma),
            pos: Some(pos),
        };
    }
    history_core::WordInfo::default()
}

#[derive(Debug, Serialize)]
pub struct LookupResponse {
    pub results: Vec<LookupResult>,
    pub status: Status,
    pub elapsed_us: u64,
}

#[tauri::command]
pub async fn lookup(app: AppHandle, text: String) -> Result<LookupResponse, String> {
    with_library(app, move |lib, status| {
        let start = Instant::now();
        let results = lib.lookup(&text).map_err(|e| e.to_string())?;
        Ok(LookupResponse {
            results,
            status: status.clone(),
            elapsed_us: start.elapsed().as_micros() as u64,
        })
    })
    .await
}

#[tauri::command]
pub async fn complete_word(app: AppHandle, prefix: String) -> Result<Vec<Completion>, String> {
    with_library(app, move |lib, _| Ok(lib.complete(&prefix, 10))).await
}

#[derive(Debug, Serialize)]
pub struct DefinitionHits {
    pub language: Language,
    pub hits: Vec<TextHit>,
}

#[tauri::command]
pub async fn search_definitions(
    app: AppHandle,
    text: String,
) -> Result<Vec<DefinitionHits>, String> {
    with_library(app, move |lib, _| {
        lib.dictionaries()
            .iter()
            .map(|d| {
                Ok(DefinitionHits {
                    language: d.language(),
                    hits: d.search_text(&text, 20).map_err(|e| e.to_string())?,
                })
            })
            .collect()
    })
    .await
}

#[tauri::command]
pub async fn dictionary_status(app: AppHandle) -> Result<Status, String> {
    with_library(app, |_, status| Ok(status.clone())).await
}

#[derive(Debug, Serialize)]
pub struct TranslateWordResponse {
    /// Um resultado por pacote bilíngue cujo idioma de origem tem a palavra
    /// (hoje só `en-pt`). Vazio se nenhum achou.
    pub results: Vec<BilingualResult>,
    pub status: Status,
    pub elapsed_us: u64,
}

/// Dicionário bilíngue: a palavra com as traduções por classe gramatical,
/// as mais frequentes primeiro, e exemplos ("anything" → pronome: nada,
/// qualquer coisa, algo).
#[tauri::command]
pub async fn translate_word(app: AppHandle, text: String) -> Result<TranslateWordResponse, String> {
    with_loaded(app, move |loaded| {
        let start = Instant::now();
        let mut results = Vec::new();
        for b in &loaded.bilingual {
            let r = b.lookup(&text).map_err(|e| e.to_string())?;
            if !r.is_empty() {
                results.push(r);
            }
        }
        Ok(TranslateWordResponse {
            results,
            status: loaded.status.clone(),
            elapsed_us: start.elapsed().as_micros() as u64,
        })
    })
    .await
}

/// A conjugação do verbo `lemma` no pacote do idioma. `None` se o pacote
/// não existir ou não tiver formas para o verbo.
#[tauri::command]
pub async fn conjugate(
    app: AppHandle,
    language: Language,
    lemma: String,
) -> Result<Option<Conjugation>, String> {
    with_library(app, move |lib, _| match lib.get(language) {
        Some(d) => d.conjugation(&lemma).map_err(|e| e.to_string()),
        None => Ok(None),
    })
    .await
}
