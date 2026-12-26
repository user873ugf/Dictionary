//! Popup que abre perto do cursor, com o foco do teclado.

use std::sync::Mutex;

use tauri::{AppHandle, Manager};

use crate::desktop::{self, Area};
use crate::layer;

pub const LABEL: &str = "popup";

/// Tamanho do popup em pixels lógicos (igual ao de `tauri.conf.json`).
pub const WIDTH: f64 = 440.0;
pub const HEIGHT: f64 = 400.0;

/// Distância entre o cursor e o canto do popup.
const GAP: f64 = 14.0;

/// Onde o popup está agora.
#[derive(Default)]
pub struct PopupState(Mutex<Option<Area>>);

/// O ponto está dentro da área.
pub fn contains(area: Area, (x, y): (i32, i32)) -> bool {
    let (x, y) = (f64::from(x), f64::from(y));
    x >= area.x && y >= area.y && x < area.x + area.width && y < area.y + area.height
}

/// Onde pôr o canto superior esquerdo do popup: abaixo e à direita do
/// cursor; se não couber, do outro lado; e sempre dentro da área útil do
/// monitor (sem a barra).
pub fn place(cursor: (f64, f64), size: (f64, f64), gap: f64, work: Area) -> (f64, f64) {
    let (cx, cy) = cursor;
    let (w, h) = size;
    let right = work.x + work.width;
    let bottom = work.y + work.height;

    let mut x = cx + gap;
    if x + w > right {
        x = cx - gap - w;
    }
    let mut y = cy + gap;
    if y + h > bottom {
        y = cy - gap - h;
    }
    x = x.min(right - w).max(work.x);
    y = y.min(bottom - h).max(work.y);
    (x.round(), y.round())
}

/// Prepara a janela do popup, ao abrir o app (na thread da interface).
pub fn init(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(LABEL)
        && !layer::prepare(&window, desktop::POPUP_NAMESPACE, layer::Keyboard::Always)
    {
        eprintln!("popup: sem camadas neste compositor, abre como janela comum");
    }
}

/// Mostra o popup perto do cursor. Chame na thread da interface.
pub fn show_near_cursor(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(LABEL) else {
        return Ok(());
    };
    if let Some(hypr) = desktop::hyprland(app)
        && let Ok((x, y)) = hypr.cursor()
        && let Some(monitor) = desktop::monitor_at(&hypr, x, y)
    {
        let work = desktop::work_area(&monitor);
        let size = (WIDTH.min(work.width), HEIGHT.min(work.height));
        let (left, top) = place((f64::from(x), f64::from(y)), size, GAP, work);
        let area = Area {
            x: left,
            y: top,
            width: size.0,
            height: size.1,
        };
        layer::place(&window, (monitor.x, monitor.y), area);
        *app.state::<PopupState>().0.lock().unwrap() = Some(area);
    }
    window.show()?;
    window.set_focus()?;
    desktop::watch_clicks(app, true);
    Ok(())
}

pub fn hide(app: &AppHandle) {
    if app.state::<PopupState>().0.lock().unwrap().take().is_some() {
        desktop::watch_clicks(app, crate::balloon::is_visible(app));
    }
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.hide();
    }
}

pub fn is_visible(app: &AppHandle) -> bool {
    app.state::<PopupState>().0.lock().unwrap().is_some()
}

/// Clique em qualquer lugar da tela: fora do popup, ele fecha.
pub fn clicked_at(app: &AppHandle, at: (i32, i32)) {
    let area = *app.state::<PopupState>().0.lock().unwrap();
    if area.is_some_and(|area| !contains(area, at)) {
        hide(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = Area {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1040.0,
    };

    #[test]
    fn opens_below_right_of_cursor() {
        assert_eq!(
            place((100.0, 100.0), (420.0, 280.0), 14.0, SCREEN),
            (114.0, 114.0)
        );
    }

    #[test]
    fn flips_near_right_and_bottom_edges() {
        let (x, y) = place((1900.0, 1000.0), (420.0, 280.0), 14.0, SCREEN);
        assert_eq!((x, y), (1900.0 - 14.0 - 420.0, 1000.0 - 14.0 - 280.0));
    }

    #[test]
    fn stays_inside_second_monitor_and_small_screens() {
        let second = Area {
            x: 1920.0,
            y: -200.0,
            width: 1280.0,
            height: 300.0,
        };
        let (x, y) = place((1925.0, -190.0), (420.0, 280.0), 14.0, second);
        assert_eq!(x, 1939.0);
        assert!(y >= -200.0 && y + 280.0 <= 100.0);
    }

    #[test]
    fn clicks_inside_and_outside() {
        let area = Area {
            x: 10.0,
            y: 10.0,
            width: 100.0,
            height: 50.0,
        };
        assert!(contains(area, (10, 10)));
        assert!(contains(area, (109, 59)));
        assert!(!contains(area, (110, 30)));
        assert!(!contains(area, (50, 5)));
    }
}
