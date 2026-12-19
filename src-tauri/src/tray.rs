//! Ícone e menu da bandeja do sistema.

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime};

use crate::{Page, show_main};

pub fn create<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Abrir Dicionário", true, None::<&str>)?;
    let history = MenuItem::with_id(app, "history", "Histórico", true, None::<&str>)?;
    let favorites = MenuItem::with_id(app, "favorites", "Favoritos", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Configurações…", true, None::<&str>)?;
    let pause = CheckMenuItem::with_id(
        app,
        "monitor_pause",
        "Pausar corretor global",
        true,
        false,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &history,
            &favorites,
            &settings,
            &PredefinedMenuItem::separator(app)?,
            &pause,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Dicionário")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app, Page::Home),
            "history" => show_main(app, Page::History),
            "favorites" => show_main(app, Page::Favorites),
            "settings" => show_main(app, Page::Settings),
            "monitor_pause" => crate::monitor::toggle_paused(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle(), Page::Home);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    app.manage(PauseItem(pause));
    Ok(())
}

/// Item "Pausar corretor global" do menu, para marcar quando a pausa muda
/// por outro lugar (o modo de teste).
struct PauseItem<R: Runtime>(CheckMenuItem<R>);

pub fn set_monitor_paused<R: Runtime>(app: &AppHandle<R>, paused: bool) {
    if let Some(item) = app.try_state::<PauseItem<R>>() {
        let _ = item.0.set_checked(paused);
    }
}
