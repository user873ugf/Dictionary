//! Tradutor de frases (fase 5): abre os modelos OPUS-MT numa thread ao
//! iniciar o app e atende o comando `translate_text`.
//!
//! Os modelos ficam em `models/opus-mt-en-pt` e `models/opus-mt-pt-en`
//! dentro das mesmas pastas onde o app procura os dicionários
//! (veja [`crate::dictionary::data_dirs`]).

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use dict_core::Language;
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};
use translate_core::{LanguagePair, ModelInfo, OpusMt, TranslateError, Translator};

use crate::SettingsState;

struct Loaded {
    engine: OpusMt,
    status: TranslatorStatus,
}

/// Modelos abertos (ou o que deu errado), para a interface.
#[derive(Debug, Clone, Serialize)]
pub struct TranslatorStatus {
    pub models: Vec<ModelInfo>,
    pub errors: Vec<String>,
    /// Pastas onde cada modelo foi procurado, na ordem.
    pub searched: Vec<String>,
    pub load_ms: u64,
}

#[derive(Default)]
pub struct TranslatorState {
    loaded: OnceLock<Loaded>,
}

pub type SharedTranslator = Arc<TranslatorState>;

/// Abre os modelos numa thread (leva de meio a alguns segundos); o comando
/// espera a carga terminar.
pub fn start_loading<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<SharedTranslator>().inner().clone();
    let dirs = crate::dictionary::data_dirs(app);
    std::thread::spawn(move || {
        let start = Instant::now();
        let (engine, errors) = OpusMt::open_dirs(&dirs);
        let status = TranslatorStatus {
            models: engine.models().iter().map(|m| m.info()).collect(),
            errors: errors.iter().map(ToString::to_string).collect(),
            searched: searched(&dirs),
            load_ms: start.elapsed().as_millis() as u64,
        };
        for e in &status.errors {
            eprintln!("tradutor: {e}");
        }
        let _ = state.loaded.set(Loaded { engine, status });
    });
}

fn searched(dirs: &[PathBuf]) -> Vec<String> {
    dirs.iter()
        .map(|d| d.join(translate_core::MODELS_DIR).display().to_string())
        .collect()
}

#[derive(Debug, Serialize)]
pub struct TranslateTextResponse {
    pub source: Language,
    pub target: Language,
    /// `None` se não houver modelo para o par (veja `error` e `status`).
    pub translation: Option<String>,
    pub error: Option<String>,
    /// Faltou o modelo deste par.
    pub missing_model: bool,
    pub status: TranslatorStatus,
    pub elapsed_ms: u64,
}

/// O outro idioma do par EN↔PT.
fn other(lang: Language) -> Language {
    match lang {
        Language::Pt => Language::En,
        Language::En => Language::Pt,
    }
}

/// Traduz uma frase ou texto. Sem `source`, detecta o idioma: texto em
/// português vai para o inglês e o resto vai para o idioma de destino das
/// configurações (português por padrão).
#[tauri::command]
pub async fn translate_text(
    app: AppHandle,
    text: String,
    source: Option<Language>,
) -> Result<TranslateTextResponse, String> {
    let target_setting = app
        .state::<SettingsState>()
        .current
        .lock()
        .unwrap()
        .target_language;
    let pair = match source {
        Some(s) => LanguagePair::new(s, other(s)),
        None => LanguagePair::for_text(&text, target_setting, other(target_setting)),
    };
    let state = app.state::<SharedTranslator>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let loaded = state.loaded.wait();
        let start = Instant::now();
        let result = loaded.engine.translate(&text, pair);
        let elapsed_ms = start.elapsed().as_millis() as u64;
        let missing_model = matches!(result, Err(TranslateError::ModelUnavailable(_)));
        let (translation, error) = match result {
            Ok(t) => (Some(t), None),
            Err(e) => (None, Some(e.to_string())),
        };
        TranslateTextResponse {
            source: pair.source,
            target: pair.target,
            translation,
            error,
            missing_model,
            status: loaded.status.clone(),
            elapsed_ms,
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn translator_status(app: AppHandle) -> Result<TranslatorStatus, String> {
    let state = app.state::<SharedTranslator>().inner().clone();
    tauri::async_runtime::spawn_blocking(move || state.loaded.wait().status.clone())
        .await
        .map_err(|e| e.to_string())
}

/// Idioma provável do texto (`None` se não der para saber), para a aba
/// Traduzir mostrar o sentido antes de traduzir.
#[tauri::command]
pub fn detect_language(text: String) -> Option<Language> {
    translate_core::detect::detect(&text)
}
