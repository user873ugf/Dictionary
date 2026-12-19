//! Busca nos dicionários (fase 3): abre os pacotes numa thread ao iniciar o
//! app e atende os comandos `lookup`, `complete_word` e `search_definitions`.
//!
//! Os pacotes (`en.sqlite`, `pt.sqlite`) são procurados, nesta ordem, em:
//! 1. `DICIONARIO_DATA_DIR`, se definida;
//! 2. a pasta de dados do app (`%APPDATA%\io.github.user873ugf.dicionario`
//!    no Windows);
//! 3. em modo de desenvolvimento, a pasta `data/` do repositório, onde o
//!    `builder` grava.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use dict_core::{Completion, Language, Library, LookupResult, TextHit};
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};

/// Variável de ambiente que aponta outra pasta de pacotes.
pub const DATA_DIR_ENV: &str = "DICIONARIO_DATA_DIR";

struct Loaded {
    library: Library,
    status: Status,
}

/// Pacotes abertos (ou o que deu errado), para a interface.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub packs: Vec<PackInfo>,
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
            errors: errors
                .iter()
                .map(|e| format!("{}: {}", e.path.display(), e.message))
                .collect(),
            searched: dirs.iter().map(|d| d.display().to_string()).collect(),
            load_ms: start.elapsed().as_millis() as u64,
        };
        for e in &status.errors {
            eprintln!("dicionário: {e}");
        }
        let _ = state.loaded.set(Loaded { library, status });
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
    let state = app.state::<SharedDict>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let loaded = state.wait();
        f(&loaded.library, &loaded.status)
    })
    .await
    .map_err(|e| e.to_string())?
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
