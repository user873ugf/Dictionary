//! Windows: UI Automation primeiro, Ctrl+C simulado como reserva.

mod clipboard;
mod keyboard;
mod uia;

use crate::{Method, SelectionError, has_text};

pub(crate) fn capture() -> Result<(String, Method), SelectionError> {
    // 1. UI Automation: lê a seleção sem tocar na área de transferência.
    //    Funciona em campos de texto nativos, Word, Edge e Chrome, mas nem
    //    todo app expõe o TextPattern.
    if let Ok(Some(text)) = uia::selected_text()
        && has_text(&text)
    {
        return Ok((text, Method::UiAutomation));
    }

    // 2. Reserva: copia com Ctrl+C e devolve a área de transferência como estava.
    match clipboard::copy_selection() {
        Ok(Some(text)) if has_text(&text) => Ok((text, Method::Clipboard)),
        Ok(_) => Err(SelectionError::NothingSelected),
        Err(e) => Err(SelectionError::Failed(e)),
    }
}
