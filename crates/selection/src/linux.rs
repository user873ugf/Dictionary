//! Linux: lê a seleção primária (o texto marcado, sem precisar copiar).
//!
//! Funciona no X11 e nos compositores Wayland com o protocolo
//! `wlr-data-control` (KDE, Sway, Hyprland). No GNOME/Wayland a leitura pode
//! falhar; a reserva (colar no popup) chega na fase 7.

use arboard::{Clipboard, GetExtLinux, LinuxClipboardKind};

use crate::{Method, SelectionError, has_text};

pub(crate) fn capture() -> Result<(String, Method), SelectionError> {
    let mut clipboard = Clipboard::new().map_err(|e| SelectionError::Failed(e.to_string()))?;
    match clipboard
        .get()
        .clipboard(LinuxClipboardKind::Primary)
        .text()
    {
        Ok(text) if has_text(&text) => Ok((text, Method::PrimarySelection)),
        Ok(_) | Err(arboard::Error::ContentNotAvailable) => Err(SelectionError::NothingSelected),
        Err(e) => Err(SelectionError::Failed(e.to_string())),
    }
}
