//! O que acontece quando um atalho dispara: captura a seleção e mostra o popup.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::popup;
use crate::shortcuts::Action;

/// Evento enviado ao popup a cada captura.
pub const EVENT: &str = "capture";

/// Resultado de uma captura, como a interface recebe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CaptureResult {
    /// Cresce a cada captura (o popup ignora resultados antigos).
    pub id: u64,
    pub action: Action,
    pub text: Option<String>,
    /// `ui_automation`, `clipboard` ou `primary_selection`.
    pub method: Option<&'static str>,
    pub truncated: bool,
    /// `lookup` (palavra/expressão) ou `sentence`.
    pub kind: &'static str,
    pub error: Option<String>,
    pub elapsed_ms: u64,
}

#[derive(Default)]
pub struct CaptureState {
    busy: AtomicBool,
    counter: AtomicU64,
    last: Mutex<Option<CaptureResult>>,
}

pub fn last<R: Runtime>(app: &AppHandle<R>) -> Option<CaptureResult> {
    app.state::<CaptureState>().last.lock().unwrap().clone()
}

pub fn kind_label(text: &str) -> &'static str {
    match dict_core::classify(text) {
        dict_core::QueryKind::Empty => "empty",
        dict_core::QueryKind::Lookup => "lookup",
        dict_core::QueryKind::Sentence => "sentence",
    }
}

fn build(
    id: u64,
    action: Action,
    result: Result<selection::Capture, selection::SelectionError>,
    elapsed: Duration,
) -> CaptureResult {
    let elapsed_ms = elapsed.as_millis() as u64;
    match result {
        Ok(c) => CaptureResult {
            id,
            action,
            kind: kind_label(&c.text),
            text: Some(c.text),
            method: Some(c.method.as_str()),
            truncated: c.truncated,
            error: None,
            elapsed_ms,
        },
        Err(e) => CaptureResult {
            id,
            action,
            text: None,
            method: None,
            truncated: false,
            kind: "empty",
            error: match e {
                selection::SelectionError::NothingSelected => None,
                other => Some(other.to_string()),
            },
            elapsed_ms,
        },
    }
}

/// Dispara a captura numa thread separada (a leitura pode levar algumas
/// centenas de ms). Ignora o atalho se uma captura já estiver em andamento.
pub fn trigger<R: Runtime>(app: &AppHandle<R>, action: Action) {
    let state = app.state::<CaptureState>();
    if state.busy.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        // Se o popup estiver aberto, ele está com o foco: esconde e devolve
        // o foco ao app de onde vem a seleção.
        if popup::is_visible(&app) {
            popup::hide(&app);
            std::thread::sleep(Duration::from_millis(120));
        }
        let start = Instant::now();
        let result = selection::capture();
        let state = app.state::<CaptureState>();
        let id = state.counter.fetch_add(1, Ordering::AcqRel) + 1;
        let payload = build(id, action, result, start.elapsed());
        *state.last.lock().unwrap() = Some(payload.clone());

        let _ = app.emit_to(popup::LABEL, EVENT, &payload);
        let app2 = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Err(e) = popup::show_near_cursor(&app2) {
                eprintln!("não foi possível mostrar o popup: {e}");
            }
        });
        state.busy.store(false, Ordering::Release);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_result_from_capture() {
        let c = selection::Capture {
            text: "went".into(),
            method: selection::Method::UiAutomation,
            truncated: false,
        };
        let r = build(3, Action::Dictionary, Ok(c), Duration::from_millis(12));
        assert_eq!(r.text.as_deref(), Some("went"));
        assert_eq!(r.method, Some("ui_automation"));
        assert_eq!(r.kind, "lookup");
        assert_eq!(r.elapsed_ms, 12);
        assert_eq!(r.error, None);
    }

    #[test]
    fn nothing_selected_is_not_an_error() {
        let r = build(
            1,
            Action::Translate,
            Err(selection::SelectionError::NothingSelected),
            Duration::ZERO,
        );
        assert_eq!(r.text, None);
        assert_eq!(r.error, None);
        let r = build(
            2,
            Action::Translate,
            Err(selection::SelectionError::Failed("x".into())),
            Duration::ZERO,
        );
        assert!(r.error.unwrap().contains('x'));
    }
}
