//! Balão com a explicação do erro em que o usuário clicou. Abre ao lado da
//! palavra e nunca recebe o teclado: o foco continua no programa.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use focus_text::Rect;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::desktop::{self, Area};
use crate::layer;
use crate::popup::contains;

pub const LABEL: &str = "balloon";
const EVENT: &str = "balloon-issue";

const WIDTH: f64 = 380.0;
const HEIGHT: f64 = 260.0;
/// A altura acompanha o conteúdo, entre estes limites.
const MIN_HEIGHT: f64 = 120.0;
const MAX_HEIGHT: f64 = 640.0;
/// Distância até a palavra.
const GAP: f64 = 4.0;
/// O clique que abriu o balão também é avisado como clique fora dele.
const OPENING_CLICK: Duration = Duration::from_millis(300);

/// Erros mostrados (sem a frase): todos os do campo, abertos no erro `index`
/// (as setas passam para os outros).
#[derive(Debug, Clone, Serialize)]
pub struct Content {
    pub issues: Vec<grammar_core::Issue>,
    pub index: usize,
}

struct Open {
    content: Content,
    /// Palavra (ou selo) ao lado da qual o balão abriu, na tela.
    anchor: Rect,
    area: Option<Area>,
    since: Instant,
}

#[derive(Default)]
pub struct BalloonState(Mutex<Option<Open>>);

/// Onde pôr o balão: logo abaixo do trecho; se não couber, acima; sempre dentro
/// da área útil do monitor.
fn position(word: Rect, size: (f64, f64), work: Area) -> (f64, f64) {
    let (w, h) = size;
    let word_top = f64::from(word.top);
    let mut y = word_top + f64::from(word.height) + GAP;
    if y + h > work.y + work.height {
        y = word_top - h - GAP;
    }
    let x = f64::from(word.left)
        .min(work.x + work.width - w)
        .max(work.x);
    y = y.min(work.y + work.height - h).max(work.y);
    (x, y)
}

/// Abre o balão ao lado de `anchor` (pixels lógicos da tela).
pub fn show(app: &AppHandle, content: Content, anchor: Rect) {
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || {
        let Some(window) = window(&app) else {
            return;
        };
        let _ = app.emit_to(LABEL, EVENT, &content);
        *app.state::<BalloonState>().0.lock().unwrap() = Some(Open {
            content,
            anchor,
            area: None,
            since: Instant::now(),
        });
        put(&app, &window, HEIGHT);
        let _ = window.show();
        desktop::watch_clicks(&app, true);
    });
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(w) = app.get_webview_window(LABEL) {
        return Some(w);
    }
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html".into()))
        .title("Dicionário")
        .decorations(false)
        .resizable(false)
        .focused(false)
        .visible(false)
        .inner_size(WIDTH, HEIGHT)
        .build()
        .inspect_err(|e| eprintln!("balão do corretor: {e}"))
        .ok()?;
    // Uma janela comum tiraria o foco do programa: sem camada, sem balão.
    if !layer::prepare(&window, desktop::BALLOON_NAMESPACE, layer::Keyboard::Never) {
        let _ = window.destroy();
        return None;
    }
    Some(window)
}

fn put(app: &AppHandle, window: &WebviewWindow, height: f64) {
    let Some(hypr) = desktop::hyprland(app) else {
        return;
    };
    let state = app.state::<BalloonState>();
    let mut open = state.0.lock().unwrap();
    let Some(open) = open.as_mut() else {
        return;
    };
    let word = open.anchor;
    let center = (word.left + word.width / 2, word.top + word.height / 2);
    let Some(monitor) = desktop::monitor_at(&hypr, center.0, center.1) else {
        return;
    };
    let work = desktop::work_area(&monitor);
    let height = height.min(work.height);
    let (x, y) = position(word, (WIDTH, height), work);
    let area = Area {
        x,
        y,
        width: WIDTH,
        height,
    };
    if open.area != Some(area) {
        open.area = Some(area);
        layer::place(window, (monitor.x, monitor.y), area);
    }
}

/// Fecha o balão (de qualquer thread).
pub fn hide(app: &AppHandle) {
    if app
        .state::<BalloonState>()
        .0
        .lock()
        .unwrap()
        .take()
        .is_none()
    {
        return;
    }
    desktop::watch_clicks(app, crate::popup::is_visible(app));
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.hide();
    }
}

pub fn is_visible(app: &AppHandle) -> bool {
    app.state::<BalloonState>().0.lock().unwrap().is_some()
}

/// Clique em qualquer lugar da tela: fora do balão, ele fecha.
pub fn clicked_at(app: &AppHandle, at: (i32, i32)) {
    let outside = app
        .state::<BalloonState>()
        .0
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|open| {
            open.since.elapsed() > OPENING_CLICK
                && open.area.is_some_and(|area| !contains(area, at))
        });
    if outside {
        hide(app);
    }
}

/// Erro atual (a janela pede ao abrir).
#[tauri::command]
pub fn balloon_issue(app: AppHandle) -> Option<Content> {
    let state = app.state::<BalloonState>();
    let open = state.0.lock().unwrap();
    open.as_ref().map(|open| open.content.clone())
}

/// O balão mediu o conteúdo: ajusta a altura para mostrar tudo sem rolar.
#[tauri::command]
pub fn balloon_fit(app: AppHandle, height: f64) {
    let height = if height.is_finite() {
        height.clamp(MIN_HEIGHT, MAX_HEIGHT)
    } else {
        HEIGHT
    };
    let _ = app.clone().run_on_main_thread(move || {
        if let Some(window) = app.get_webview_window(LABEL) {
            put(&app, &window, height);
        }
    });
}

#[tauri::command]
pub fn balloon_hide(app: AppHandle) {
    hide(&app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_below_or_above_the_word() {
        let work = Area {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1040.0,
        };
        let word = |left, top| Rect {
            left,
            top,
            width: 40,
            height: 20,
        };
        let size = (380.0, 260.0);
        assert_eq!(position(word(100, 100), size, work), (100.0, 124.0));
        // Perto do fim da tela: acima da palavra.
        assert_eq!(position(word(100, 900), size, work), (100.0, 636.0));
        // Perto da borda direita: encostado nela.
        assert_eq!(position(word(1800, 100), size, work), (1540.0, 124.0));
    }
}
