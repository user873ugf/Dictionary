//! Captura do texto selecionado no app em primeiro plano.
//!
//! Cada sistema tem um método principal e uma reserva:
//!
//! | Sistema       | Principal                    | Reserva                                  |
//! | ------------- | ---------------------------- | ---------------------------------------- |
//! | Windows       | UI Automation (TextPattern)  | Ctrl+C simulado, restaurando a área de transferência |
//! | Linux         | Seleção primária             | (fase 7)                                 |
//! | macOS         | (fase 7)                     | (fase 7)                                 |
//!
//! [`capture`] é bloqueante (pode levar algumas centenas de milissegundos na
//! reserva) e deve ser chamada fora da thread da interface.

#[cfg(all(unix, not(target_os = "macos")))]
mod linux;
#[cfg(windows)]
mod windows;

use std::fmt;

/// Limite de caracteres guardados de uma captura. Seleções maiores são cortadas.
pub const MAX_CHARS: usize = 5_000;

/// Família de métodos de captura do sistema atual.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// UI Automation (TextPattern); reserva: Ctrl+C simulado.
    Windows,
    /// API de Acessibilidade (`AXSelectedText`); reserva: Cmd+C simulado.
    MacOs,
    /// Seleção primária do X11; reserva: Ctrl+C simulado.
    LinuxX11,
    /// `wl-paste --primary`; reserva: colar no popup.
    LinuxWayland,
    Unsupported,
}

/// Detecta o método de captura a partir do sistema e das variáveis de ambiente.
pub fn detect() -> Backend {
    detect_with(std::env::consts::OS, |key| std::env::var(key).ok())
}

/// Versão testável de [`detect`].
pub fn detect_with(os: &str, env: impl Fn(&str) -> Option<String>) -> Backend {
    match os {
        "windows" => Backend::Windows,
        "macos" => Backend::MacOs,
        "linux" | "freebsd" | "openbsd" | "netbsd" => {
            let wayland = env("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
                || env("XDG_SESSION_TYPE").is_some_and(|v| v.eq_ignore_ascii_case("wayland"));
            if wayland {
                Backend::LinuxWayland
            } else {
                Backend::LinuxX11
            }
        }
        _ => Backend::Unsupported,
    }
}

/// Método que de fato leu o texto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    UiAutomation,
    Clipboard,
    PrimarySelection,
}

impl Method {
    /// Nome curto, estável, usado na interface.
    pub fn as_str(self) -> &'static str {
        match self {
            Method::UiAutomation => "ui_automation",
            Method::Clipboard => "clipboard",
            Method::PrimarySelection => "primary_selection",
        }
    }
}

/// Texto capturado e o método que o leu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    pub text: String,
    pub method: Method,
    /// `true` se a seleção passou de [`MAX_CHARS`] e foi cortada.
    pub truncated: bool,
}

/// Erros da captura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionError {
    /// Nenhum método achou texto selecionado.
    NothingSelected,
    /// O sistema ainda não tem método de captura.
    NotImplemented(Backend),
    /// Falha do sistema (COM, área de transferência etc.).
    Failed(String),
}

impl fmt::Display for SelectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SelectionError::NothingSelected => write!(f, "nenhum texto selecionado"),
            SelectionError::NotImplemented(b) => {
                write!(f, "captura ainda não implementada para {b:?}")
            }
            SelectionError::Failed(msg) => write!(f, "falha ao ler a seleção: {msg}"),
        }
    }
}

impl std::error::Error for SelectionError {}

/// Lê o texto selecionado no app em primeiro plano, tentando o método
/// principal do sistema e depois a reserva.
pub fn capture() -> Result<Capture, SelectionError> {
    let (raw, method) = capture_raw()?;
    clean(&raw)
        .map(|(text, truncated)| Capture {
            text,
            method,
            truncated,
        })
        .ok_or(SelectionError::NothingSelected)
}

/// Atalho para quem só quer o texto.
pub fn selected_text() -> Result<String, SelectionError> {
    capture().map(|c| c.text)
}

#[cfg(windows)]
fn capture_raw() -> Result<(String, Method), SelectionError> {
    windows::capture()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn capture_raw() -> Result<(String, Method), SelectionError> {
    linux::capture()
}

#[cfg(not(any(windows, all(unix, not(target_os = "macos")))))]
fn capture_raw() -> Result<(String, Method), SelectionError> {
    Err(SelectionError::NotImplemented(detect()))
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

/// `true` se o texto tem algo além de espaços (usado pelos métodos para
/// decidir se passam para a reserva).
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn has_text(s: &str) -> bool {
    s.chars().any(|c| !c.is_whitespace() && c != '\0')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn detects_desktop_systems() {
        assert_eq!(detect_with("windows", no_env), Backend::Windows);
        assert_eq!(detect_with("macos", no_env), Backend::MacOs);
        assert_eq!(detect_with("linux", no_env), Backend::LinuxX11);
        assert_eq!(detect_with("android", no_env), Backend::Unsupported);
    }

    #[test]
    fn detects_wayland_sessions() {
        let wayland_display = |k: &str| (k == "WAYLAND_DISPLAY").then(|| "wayland-0".to_string());
        assert_eq!(detect_with("linux", wayland_display), Backend::LinuxWayland);
        let session_type = |k: &str| (k == "XDG_SESSION_TYPE").then(|| "wayland".to_string());
        assert_eq!(detect_with("linux", session_type), Backend::LinuxWayland);
        let x11 = |k: &str| (k == "XDG_SESSION_TYPE").then(|| "x11".to_string());
        assert_eq!(detect_with("linux", x11), Backend::LinuxX11);
    }

    #[test]
    fn current_system_is_supported() {
        assert_ne!(detect(), Backend::Unsupported);
    }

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
        assert!(!has_text(" \n\0"));
        assert!(has_text(" a "));
    }

    #[test]
    fn clean_truncates_long_text_on_char_boundary() {
        let long = "ç".repeat(MAX_CHARS + 10);
        let (text, truncated) = clean(&long).unwrap();
        assert!(truncated);
        assert_eq!(text.chars().count(), MAX_CHARS);
    }

    #[test]
    fn method_names_are_stable() {
        assert_eq!(Method::UiAutomation.as_str(), "ui_automation");
        assert_eq!(Method::Clipboard.as_str(), "clipboard");
        assert_eq!(Method::PrimarySelection.as_str(), "primary_selection");
    }
}
