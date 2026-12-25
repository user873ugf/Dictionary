//! Captura do texto selecionado no app em primeiro plano.
//!
//! Lê a seleção primária (o texto marcado, sem precisar copiar) pelo
//! protocolo `wlr-data-control`, que o Hyprland oferece.
//!
//! [`capture`] é bloqueante e deve ser chamada fora da thread da interface.

use std::fmt;

use arboard::{Clipboard, GetExtLinux, LinuxClipboardKind};

/// Limite de caracteres guardados de uma captura. Seleções maiores são cortadas.
pub const MAX_CHARS: usize = 5_000;

/// Texto capturado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    pub text: String,
    /// `true` se a seleção passou de [`MAX_CHARS`] e foi cortada.
    pub truncated: bool,
}

/// Erros da captura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionError {
    /// Não há texto selecionado.
    NothingSelected,
    /// Falha ao falar com o compositor.
    Failed(String),
}

impl fmt::Display for SelectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SelectionError::NothingSelected => write!(f, "nenhum texto selecionado"),
            SelectionError::Failed(msg) => write!(f, "falha ao ler a seleção: {msg}"),
        }
    }
}

impl std::error::Error for SelectionError {}

/// Lê o texto selecionado no app em primeiro plano.
pub fn capture() -> Result<Capture, SelectionError> {
    let failed = |e: arboard::Error| SelectionError::Failed(e.to_string());
    let raw = match Clipboard::new()
        .map_err(failed)?
        .get()
        .clipboard(LinuxClipboardKind::Primary)
        .text()
    {
        Ok(text) => text,
        Err(arboard::Error::ContentNotAvailable) => return Err(SelectionError::NothingSelected),
        Err(e) => return Err(failed(e)),
    };
    clean(&raw)
        .map(|(text, truncated)| Capture { text, truncated })
        .ok_or(SelectionError::NothingSelected)
}

/// Limpa o texto capturado: tira espaços das pontas e caracteres nulos,
/// normaliza quebras de linha e corta em [`MAX_CHARS`].
/// Devolve `None` se não sobrar nada.
pub fn clean(raw: &str) -> Option<(String, bool)> {
    let text = raw
        .replace("\r\n", "\n")
        .replace(['\r'], "\n")
        .replace('\0', "");
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    match text.char_indices().nth(MAX_CHARS) {
        Some((cut, _)) => Some((text[..cut].trim_end().to_string(), true)),
        None => Some((text.to_string(), false)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_trims_and_normalizes_newlines() {
        assert_eq!(
            clean("  hello\r\nworld\r\0 "),
            Some(("hello\nworld".to_string(), false))
        );
    }

    #[test]
    fn clean_rejects_blank_text() {
        assert_eq!(clean(""), None);
        assert_eq!(clean(" \r\n\t\0"), None);
    }

    #[test]
    fn clean_truncates_long_text_on_char_boundary() {
        let long = "ç".repeat(MAX_CHARS + 10);
        let (text, truncated) = clean(&long).unwrap();
        assert!(truncated);
        assert_eq!(text.chars().count(), MAX_CHARS);
    }
}
