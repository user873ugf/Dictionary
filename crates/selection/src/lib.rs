//! Captura do texto selecionado no app em primeiro plano.
//!
//! Fase 0: detecção do método de captura de cada sistema. As implementações
//! (UI Automation no Windows, Acessibilidade no macOS, seleção primária no
//! Linux) chegam na fase 1, começando pelo Windows.

/// Método de captura usado no sistema atual.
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

/// Erros da captura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionError {
    NotImplemented(Backend),
}

impl std::fmt::Display for SelectionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SelectionError::NotImplemented(b) => {
                write!(f, "captura ainda não implementada para {b:?}")
            }
        }
    }
}

impl std::error::Error for SelectionError {}

/// Lê o texto selecionado. Implementado na fase 1.
pub fn selected_text() -> Result<String, SelectionError> {
    Err(SelectionError::NotImplemented(detect()))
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
}
