//! Popup que abre perto do cursor.

use tauri::{AppHandle, Manager, PhysicalPosition, Runtime};

pub const LABEL: &str = "popup";

/// Tamanho do popup em pixels lógicos (igual ao de `tauri.conf.json`).
pub const WIDTH: f64 = 420.0;
pub const HEIGHT: f64 = 280.0;

/// Distância entre o cursor e o canto do popup, em pixels lógicos.
const GAP: f64 = 14.0;

/// Retângulo em pixels físicos.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Onde pôr o canto superior esquerdo do popup: abaixo e à direita do
/// cursor; se não couber, do outro lado; e sempre dentro da área útil do
/// monitor (sem a barra de tarefas).
pub fn place(cursor: (f64, f64), size: (f64, f64), gap: f64, work: Rect) -> (f64, f64) {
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

/// Mostra o popup perto do cursor e dá foco a ele.
pub fn show_near_cursor<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(LABEL) else {
        return Ok(());
    };
    let cursor = app.cursor_position()?;
    let monitor = match app.monitor_from_point(cursor.x, cursor.y)? {
        Some(m) => Some(m),
        None => app.primary_monitor()?,
    };
    if let Some(monitor) = monitor {
        let scale = monitor.scale_factor();
        let area = monitor.work_area();
        let work = Rect {
            x: area.position.x as f64,
            y: area.position.y as f64,
            width: area.size.width as f64,
            height: area.size.height as f64,
        };
        let (x, y) = place(
            (cursor.x, cursor.y),
            (WIDTH * scale, HEIGHT * scale),
            GAP * scale,
            work,
        );
        window.set_position(PhysicalPosition::new(x as i32, y as i32))?;
    }
    window.show()?;
    window.unminimize()?;
    window.set_focus()?;
    Ok(())
}

pub fn hide<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.hide();
    }
}

pub fn is_visible<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window(LABEL)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect {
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
        let second = Rect {
            x: 1920.0,
            y: -200.0,
            width: 1280.0,
            height: 300.0,
        };
        let (x, y) = place((1925.0, -190.0), (420.0, 280.0), 14.0, second);
        assert_eq!(x, 1939.0);
        assert!(y >= -200.0 && y + 280.0 <= 100.0);
    }
}
