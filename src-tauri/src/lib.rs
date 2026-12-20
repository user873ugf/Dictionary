//! App Tauri: bandeja, atalhos globais, popup e comandos chamados pela interface.
//!
//! O app fica na bandeja. A janela principal (`main`) abre pelo ícone da
//! bandeja; o popup (`popup`) abre perto do cursor quando um atalho dispara.
//! Fechar qualquer janela só a esconde; o app sai pelo menu da bandeja.

mod audio;
mod capture;
mod dictionary;
mod documents;
mod flashcards;
mod grammar;
mod library;
mod mcp;
mod mcp_decks;
mod monitor;
mod overlay;
mod popup;
mod settings;
mod shortcuts;
mod translator;
mod tray;

use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use settings::Settings;
use tauri::{AppHandle, Emitter, Manager, RunEvent, Runtime, WindowEvent};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_global_shortcut::ShortcutState as KeyState;

use capture::{CaptureResult, CaptureState};
use shortcuts::{Report, ShortcutState};

/// Argumento passado pelo início automático: abre só na bandeja.
pub const AUTOSTART_ARG: &str = "--autostart";

/// Página da janela principal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Page {
    Home,
    Translate,
    /// Aba Corrigir (corretor de texto).
    Check,
    History,
    Favorites,
    Settings,
    About,
}

/// Configurações em memória e onde ficam salvas.
pub struct SettingsState {
    path: PathBuf,
    current: Mutex<Settings>,
}

/// Informações mostradas na tela inicial.
#[derive(Debug, Serialize)]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub os: &'static str,
    pub selection_backend: String,
    pub settings: Settings,
}

pub fn app_info(settings: Settings) -> AppInfo {
    AppInfo {
        name: "Dicionário",
        version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        selection_backend: format!("{:?}", selection::detect()),
        settings,
    }
}

/// Mostra a janela principal na página pedida.
pub fn show_main<R: Runtime>(app: &AppHandle<R>, page: Page) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = app.emit_to("main", "navigate", page);
    }
}

fn current_settings<R: Runtime>(app: &AppHandle<R>) -> Settings {
    app.state::<SettingsState>().current.lock().unwrap().clone()
}

/// Liga ou desliga o início automático. Devolve a mensagem de erro, se houver.
fn apply_autostart<R: Runtime>(app: &AppHandle<R>, enabled: bool) -> Result<(), String> {
    let launcher = app.autolaunch();
    if launcher.is_enabled().unwrap_or(!enabled) == enabled {
        return Ok(());
    }
    if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    }
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_app_info(app: AppHandle) -> AppInfo {
    app_info(current_settings(&app))
}

/// Classifica o texto em "consultar" ou "traduzir" (usado pela caixa de teste da interface).
#[tauri::command]
fn classify_query(text: String) -> &'static str {
    capture::kind_label(&text)
}

#[derive(Debug, Serialize)]
struct SettingsView {
    settings: Settings,
    defaults: Settings,
    /// Erros do registro atual dos atalhos (ex.: outro programa já usa).
    status: Report,
    /// Estado real do início automático no sistema.
    autostart_enabled: Option<bool>,
    os: &'static str,
}

#[tauri::command]
fn get_settings(app: AppHandle) -> SettingsView {
    SettingsView {
        settings: current_settings(&app),
        defaults: Settings::default(),
        status: shortcuts::status(&app),
        autostart_enabled: app.autolaunch().is_enabled().ok(),
        os: std::env::consts::OS,
    }
}

/// Checa os atalhos enquanto o usuário edita (sem salvar).
#[tauri::command]
fn check_shortcuts(app: AppHandle, shortcuts: settings::Shortcuts) -> Report {
    shortcuts::check_available(&app, &shortcuts)
}

/// Salva as configurações. Devolve os avisos; em caso de erro nada muda.
#[tauri::command]
fn save_settings(app: AppHandle, settings: Settings) -> Result<Report, Report> {
    let state = app.state::<SettingsState>();
    let old = state.current.lock().unwrap().clone();

    let mut report = shortcuts::validate(&settings.shortcuts, std::env::consts::OS);
    if !report.is_ok() {
        return Err(report);
    }
    if settings.shortcuts != old.shortcuts {
        shortcuts::apply(&app, &settings.shortcuts)?;
    }
    let mcp_changed = settings.mcp != old.mcp;
    if let Err(e) = apply_autostart(&app, settings.autostart) {
        report.warnings.push(shortcuts::Issue {
            field: shortcuts::Action::Translate,
            message: format!("Não foi possível mudar o início automático: {e}"),
        });
    }
    if let Err(e) = settings.save(&state.path) {
        report.warnings.push(shortcuts::Issue {
            field: shortcuts::Action::Translate,
            message: format!("As configurações valem até fechar o app, mas não foram salvas: {e}"),
        });
    }
    *state.current.lock().unwrap() = settings;
    if mcp_changed && let Err(e) = mcp::apply(&app) {
        report.warnings.push(shortcuts::Issue {
            field: shortcuts::Action::Translate,
            message: e,
        });
    }
    Ok(report)
}

/// Pausa os atalhos enquanto o usuário grava um novo.
#[tauri::command]
fn set_shortcuts_paused(app: AppHandle, paused: bool) {
    shortcuts::set_paused(&app, paused);
}

#[tauri::command]
fn get_last_capture(app: AppHandle) -> Option<CaptureResult> {
    capture::last(&app)
}

#[tauri::command]
fn hide_popup(app: AppHandle) {
    popup::hide(&app);
}

#[tauri::command]
fn open_main(app: AppHandle, page: Page) {
    popup::hide(&app);
    show_main(&app, page);
}

/// Abre a janela principal na busca, já consultando o texto.
#[tauri::command]
fn open_search(app: AppHandle, text: String) {
    popup::hide(&app);
    show_main(&app, Page::Home);
    let _ = app.emit_to("main", "search", text);
}

/// Abre a aba Corrigir da janela principal com o texto, já verificando.
#[tauri::command]
fn open_check(app: AppHandle, text: String) {
    popup::hide(&app);
    show_main(&app, Page::Check);
    let _ = app.emit_to("main", "check-text", text);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // `Dicionario.exe --mcp`: aberto pelo Claude Desktop (ou outro cliente
    // MCP) só para ligar o stdio ao app; não abre janela.
    if mcp::is_proxy_invocation() {
        mcp::run_proxy();
        return;
    }
    tauri::Builder::default()
        // Precisa ser o primeiro plugin: uma segunda cópia do app só traz a
        // janela da primeira para a frente.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // A ponte MCP abre o app só para garantir que ele está na bandeja.
            if !args.iter().any(|a| a == mcp_core::WAKE_ARG) {
                show_main(app, Page::Home);
            }
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(AUTOSTART_ARG)
                .build(),
        )
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state == KeyState::Pressed
                        && let Some(action) = shortcuts::action_for(app, shortcut)
                    {
                        capture::trigger(app, action);
                    }
                })
                .build(),
        )
        .manage(ShortcutState::default())
        .manage(CaptureState::default())
        .manage(dictionary::SharedDict::default())
        .manage(translator::SharedTranslator::default())
        .manage(grammar::SharedGrammar::default())
        .manage(monitor::MonitorState::default())
        .manage(overlay::OverlayState::default())
        .setup(|app| {
            let handle = app.handle();
            let path = app.path().app_config_dir()?.join(settings::FILE_NAME);
            let loaded = Settings::load(&path);
            let data_dir = app.path().app_data_dir()?;
            app.manage(library::LibraryState::open(data_dir.clone()));
            app.manage(flashcards::FlashcardsState::open(&data_dir));
            app.manage(SettingsState {
                path,
                current: Mutex::new(loaded.clone()),
            });

            dictionary::start_loading(handle);
            translator::start_loading(handle);
            library::start_backfill(handle);
            grammar::init(handle, loaded.grammar.start_with_app);
            tray::create(handle)?;
            monitor::start(handle);
            app.manage(mcp::McpState::new(handle));
            let _ = mcp::apply(handle);
            let shortcuts_ok = shortcuts::apply_at_startup(handle, &loaded.shortcuts);

            // Em modo dev o executável fica em target/debug; só sincroniza o
            // início automático em builds de release (ou quando o usuário
            // muda a opção nas configurações).
            if !cfg!(debug_assertions)
                && let Err(e) = apply_autostart(handle, loaded.autostart)
            {
                eprintln!("início automático: {e}");
            }

            let from_autostart =
                std::env::args().any(|a| a == AUTOSTART_ARG || a == mcp_core::WAKE_ARG);
            if !shortcuts_ok {
                show_main(handle, Page::Settings);
            } else if !from_autostart {
                show_main(handle, Page::Home);
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
            }
            WindowEvent::Focused(false) if window.label() == popup::LABEL => {
                let _ = window.hide();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            classify_query,
            get_settings,
            check_shortcuts,
            save_settings,
            set_shortcuts_paused,
            get_last_capture,
            hide_popup,
            open_main,
            open_search,
            open_check,
            dictionary::lookup,
            dictionary::complete_word,
            dictionary::search_definitions,
            dictionary::dictionary_status,
            dictionary::translate_word,
            dictionary::conjugate,
            documents::read_document,
            documents::save_translation,
            translator::detect_language,
            translator::translate_text,
            translator::translator_status,
            library::get_history,
            library::record_history,
            library::record_translation,
            library::commands::record_correction,
            library::commands::set_correction_replacement,
            library::get_stats,
            library::remove_history,
            library::clear_history,
            library::get_favorites,
            library::set_favorite,
            flashcards::flashcards_preview,
            flashcards::flashcards_save_csv,
            flashcards::decks_list,
            flashcards::deck_create,
            flashcards::deck_add_cards,
            flashcards::deck_cards,
            flashcards::deck_rename,
            flashcards::deck_delete,
            flashcards::deck_update_card,
            flashcards::deck_remove_card,
            flashcards::deck_save_csv,
            audio::pronunciation_audio,
            grammar::grammar_check,
            grammar::grammar_status,
            grammar::grammar_start,
            grammar::grammar_install,
            grammar::grammar_cancel_install,
            grammar::grammar_uninstall,
            grammar::grammar_personal,
            grammar::grammar_set_word,
            grammar::grammar_set_rule,
            monitor::monitor_status,
            monitor::monitor_set_paused,
            monitor::monitor_recheck,
            overlay::balloon_hide,
            overlay::overlay_marks,
            overlay::balloon_issue,
            overlay::badge_count,
            overlay::balloon_fit,
            overlay::badge_open,
            mcp::mcp_status,
            mcp::mcp_add_to_claude,
        ])
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o app")
        .run(|app, event| {
            // Fecha o servidor do corretor (Java) junto com o app.
            if let RunEvent::Exit = event {
                grammar::stop(app);
                mcp::shutdown(app);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_info_has_version_and_settings() {
        let info = app_info(Settings::default());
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
