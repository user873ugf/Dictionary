//! App Tauri: bandeja, atalhos globais, popup e comandos chamados pela interface.
//!
//! O app fica na bandeja. A janela principal (`main`) abre pelo ícone da
//! bandeja; o popup (`popup`) abre perto do cursor quando um atalho dispara.
//! Fechar qualquer janela só a esconde; o app sai pelo menu da bandeja.

mod address_bar;
mod audio;
mod autostart;
mod balloon;
mod capture;
mod desktop;
mod dictionary;
mod documents;
mod flashcards;
mod grammar;
mod launcher;
mod layer;
mod library;
mod marks;
mod mcp;
mod mcp_flashcards;
mod monitor;
mod plugin;
mod popup;
mod settings;
mod shortcuts;
mod translator;
mod tray;
mod web_apps;
mod xray;

use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use settings::Settings;
use tauri::{AppHandle, Emitter, Manager, RunEvent, Runtime, WindowEvent};

use capture::{CaptureResult, CaptureState};
use shortcuts::{Action, Report, ShortcutState};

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
    /// Aba Raio-X (classe e função de cada palavra).
    Xray,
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
    pub settings: Settings,
}

pub fn app_info(settings: Settings) -> AppInfo {
    AppInfo {
        name: "Dicionário",
        version: env!("CARGO_PKG_VERSION"),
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

/// O que a linha de comando pede (`dicionario --traduzir`): dá para pôr o
/// comando num atalho do próprio Hyprland.
fn action_in(args: &[String]) -> Option<Action> {
    args.iter()
        .find_map(|a| Action::from_id(a.strip_prefix("--")?))
}

/// Aberto pelo sistema ou pela ponte MCP: fica só na bandeja.
fn stays_in_tray(args: &[String]) -> bool {
    args.iter()
        .any(|a| a == AUTOSTART_ARG || a == mcp_core::WAKE_ARG)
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
}

#[tauri::command]
fn get_settings(app: AppHandle) -> SettingsView {
    SettingsView {
        settings: current_settings(&app),
        defaults: Settings::default(),
        status: shortcuts::status(&app),
        autostart_enabled: Some(autostart::is_enabled()),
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

    let mut report = shortcuts::validate(&settings.shortcuts);
    if !report.is_ok() {
        return Err(report);
    }
    if settings.shortcuts != old.shortcuts {
        shortcuts::apply(&app, &settings.shortcuts)?;
    }
    let mcp_changed = settings.mcp != old.mcp;
    // Só quando a opção muda, para um teste em modo dev não trocar o programa
    // que abre com o sistema.
    if settings.autostart != autostart::is_enabled()
        && let Err(e) = autostart::set(settings.autostart)
    {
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
    monitor::wake(&app);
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

pub fn run() {
    // `dicionario --mcp`: aberto pelo Claude Desktop (ou outro cliente
    // MCP) só para ligar o stdio ao app; não abre janela.
    if mcp::is_proxy_invocation() {
        mcp::run_proxy();
        return;
    }
    if std::env::args().any(|a| a == AUTOSTART_ARG) {
        autostart::wait_for_session();
    }
    tauri::Builder::default()
        // Precisa ser o primeiro plugin: uma segunda cópia do app só traz a
        // janela da primeira para a frente.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if let Some(action) = action_in(&args) {
                capture::trigger(app, action);
            } else if !stays_in_tray(&args) {
                show_main(app, Page::Home);
            }
        }))
        .manage(desktop::Desktop::default())
        .manage(ShortcutState::default())
        .manage(CaptureState::default())
        .manage(dictionary::SharedDict::default())
        .manage(translator::SharedTranslator::default())
        .manage(grammar::SharedGrammar::default())
        .manage(xray::SharedXray::default())
        .manage(monitor::MonitorState::default())
        .manage(plugin::PluginState::default())
        .manage(popup::PopupState::default())
        .manage(balloon::BalloonState::default())
        .setup(|app| {
            let handle = app.handle();
            let path = app.path().app_config_dir()?.join(settings::FILE_NAME);
            let loaded = Settings::load(&path);
            let data_dir = app.path().app_data_dir()?;
            app.manage(library::LibraryState::open(data_dir));
            app.manage(SettingsState {
                path,
                current: Mutex::new(loaded.clone()),
            });

            dictionary::start_loading(handle);
            translator::start_loading(handle);
            library::start_backfill(handle);
            grammar::init(handle, loaded.grammar.start_with_app);
            xray::init(handle);
            tray::create(handle)?;
            popup::init(handle);
            desktop::start(handle);
            monitor::start(handle);
            launcher::install();
            web_apps::refresh(handle);
            app.manage(mcp::McpState::new(handle));
            let _ = mcp::apply(handle);
            let shortcuts_ok = shortcuts::apply_at_startup(handle, &loaded.shortcuts);

            // Em modo dev o executável fica em target/debug; só sincroniza o
            // início automático em builds de release (ou quando o usuário
            // muda a opção nas configurações).
            if !cfg!(debug_assertions)
                && let Err(e) = autostart::set(loaded.autostart)
            {
                eprintln!("início automático: {e}");
            }

            let args: Vec<String> = std::env::args().collect();
            if let Some(action) = action_in(&args) {
                capture::trigger(handle, action);
            } else if !shortcuts_ok {
                show_main(handle, Page::Settings);
            } else if !stays_in_tray(&args) {
                show_main(handle, Page::Home);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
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
            audio::pronunciation_audio,
            audio::speak_text,
            grammar::grammar_check,
            grammar::grammar_status,
            grammar::grammar_start,
            grammar::grammar_install,
            grammar::grammar_cancel_install,
            grammar::grammar_uninstall,
            grammar::grammar_personal,
            grammar::grammar_set_word,
            grammar::grammar_set_rule,
            xray::xray_status,
            xray::xray_install,
            xray::xray_cancel_install,
            xray::xray_uninstall,
            xray::xray_split,
            xray::xray_analyze,
            xray::xray_correct,
            monitor::monitor_status,
            monitor::monitor_set_enabled,
            monitor::monitor_set_paused,
            monitor::monitor_recheck,
            plugin::marks_retry,
            web_apps::web_apps_status,
            web_apps::web_apps_set,
            balloon::balloon_issue,
            balloon::balloon_fit,
            balloon::balloon_hide,
            mcp::mcp_status,
            mcp::mcp_add_to_claude,
        ])
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o app")
        .run(|app, event| {
            // Fecha o servidor do corretor (Java) junto com o app.
            if let RunEvent::Exit = event {
                monitor::shutdown(app);
                shortcuts::shutdown(app);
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
