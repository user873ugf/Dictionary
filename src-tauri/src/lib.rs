//! App Tauri: janela principal e comandos chamados pela interface.
//!
//! Fase 0: uma janela com informações do app. Bandeja, atalhos globais e
//! popup chegam na fase 1.

mod settings;

use serde::Serialize;
use settings::Settings;

/// Informações mostradas na tela inicial da fase 0.
#[derive(Debug, Serialize)]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub os: &'static str,
    pub selection_backend: String,
    pub settings: Settings,
}

pub fn app_info() -> AppInfo {
    AppInfo {
        name: "Dicionário",
        version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        selection_backend: format!("{:?}", selection::detect()),
        settings: Settings::default(),
    }
}

#[tauri::command]
fn get_app_info() -> AppInfo {
    app_info()
}

/// Classifica o texto em "consultar" ou "traduzir" (usado pela caixa de teste da interface).
#[tauri::command]
fn classify_query(text: String) -> &'static str {
    match dict_core::classify(&text) {
        dict_core::QueryKind::Empty => "empty",
        dict_core::QueryKind::Lookup => "lookup",
        dict_core::QueryKind::Sentence => "sentence",
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_app_info, classify_query])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o app");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_has_version_and_defaults() {
        let info = app_info();
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(info.settings, Settings::default());
    }

    #[test]
    fn classify_query_labels() {
        assert_eq!(classify_query("went".into()), "lookup");
        assert_eq!(classify_query("I went home.".into()), "sentence");
        assert_eq!(classify_query("  ".into()), "empty");
    }
}
