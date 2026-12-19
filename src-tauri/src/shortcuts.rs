//! Atalhos globais: validação, aviso de conflitos e registro no sistema.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};

use crate::settings::Shortcuts;

/// O que cada atalho faz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Translate,
    Dictionary,
    /// Corrigir o texto selecionado.
    Check,
}

impl Action {
    pub const ALL: [Action; 3] = [Action::Translate, Action::Dictionary, Action::Check];
}

fn accelerator(shortcuts: &Shortcuts, action: Action) -> &str {
    match action {
        Action::Translate => &shortcuts.translate,
        Action::Dictionary => &shortcuts.dictionary,
        Action::Check => &shortcuts.check,
    }
}

/// Um problema num dos atalhos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub field: Action,
    pub message: String,
}

/// Resultado da checagem: erros impedem salvar, avisos só informam.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    pub errors: Vec<Issue>,
    pub warnings: Vec<Issue>,
}

impl Report {
    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }

    fn error(&mut self, field: Action, message: impl Into<String>) {
        self.errors.push(Issue {
            field,
            message: message.into(),
        });
    }

    fn warning(&mut self, field: Action, message: impl Into<String>) {
        self.warnings.push(Issue {
            field,
            message: message.into(),
        });
    }
}

pub fn parse(accelerator: &str) -> Result<Shortcut, String> {
    accelerator
        .parse::<Shortcut>()
        .map_err(|_| format!("\"{accelerator}\" não é um atalho válido."))
}

fn is_function_key(code: Code) -> bool {
    use Code::*;
    matches!(
        code,
        F1 | F2
            | F3
            | F4
            | F5
            | F6
            | F7
            | F8
            | F9
            | F10
            | F11
            | F12
            | F13
            | F14
            | F15
            | F16
            | F17
            | F18
            | F19
            | F20
            | F21
            | F22
            | F23
            | F24
    )
}

/// Teclas que, com Ctrl+Alt (= AltGr), digitam símbolos no teclado ABNT2.
fn is_abnt2_altgr_key(code: Code) -> bool {
    use Code::*;
    matches!(
        code,
        Digit1
            | Digit2
            | Digit3
            | Digit4
            | Digit5
            | Digit6
            | Equal
            | KeyQ
            | KeyW
            | KeyE
            | KeyC
            | BracketLeft
            | BracketRight
            | Slash
            | IntlRo
    )
}

/// Combinações que o sistema reserva e que nunca chegariam ao app.
fn is_reserved(s: &Shortcut) -> bool {
    let ctrl_alt = Modifiers::CONTROL | Modifiers::ALT;
    let ctrl_shift = Modifiers::CONTROL | Modifiers::SHIFT;
    (s.mods == ctrl_alt && s.key == Code::Delete)
        || (s.mods == Modifiers::ALT && matches!(s.key, Code::F4 | Code::Tab | Code::Escape))
        || (s.mods == Modifiers::CONTROL && s.key == Code::Escape)
        || (s.mods == ctrl_shift && s.key == Code::Escape)
        || (s.mods == Modifiers::SUPER && s.key == Code::KeyL)
}

/// Checa um atalho sozinho. `os` é `std::env::consts::OS`.
fn validate_one(
    field: Action,
    accelerator: &str,
    os: &str,
    report: &mut Report,
) -> Option<Shortcut> {
    let s = match parse(accelerator) {
        Ok(s) => s,
        Err(e) => {
            report.error(field, e);
            return None;
        }
    };
    let strong = Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER;
    if !s.mods.intersects(strong) && !is_function_key(s.key) {
        report.error(
            field,
            "Use Ctrl, Alt ou Win junto com a tecla, senão o atalho atrapalha a digitação.",
        );
        return Some(s);
    }
    if is_reserved(&s) {
        report.error(field, "Essa combinação é reservada pelo sistema.");
        return Some(s);
    }
    let plain_ctrl =
        s.mods == Modifiers::CONTROL || s.mods == Modifiers::CONTROL | Modifiers::SHIFT;
    if plain_ctrl {
        report.warning(
            field,
            "Combinações só com Ctrl costumam ser usadas pelos programas (copiar, salvar, \
             buscar…). Enquanto o app estiver aberto, elas deixam de funcionar neles.",
        );
    }
    if s.mods.contains(Modifiers::SUPER) && os == "windows" {
        report.warning(
            field,
            "O Windows usa muitos atalhos com a tecla Win; este pode já estar ocupado.",
        );
    }
    if s.mods == Modifiers::CONTROL | Modifiers::ALT && is_abnt2_altgr_key(s.key) && os != "macos" {
        report.warning(
            field,
            "No teclado ABNT2, Ctrl+Alt com essa tecla equivale a AltGr e digita um símbolo \
             (¹, ², /, ?, °…). O atalho vai impedir de digitá-lo.",
        );
    }
    if os == "linux" && s.mods == Modifiers::CONTROL | Modifiers::ALT && s.key == Code::KeyT {
        report.warning(field, "No Ubuntu/GNOME, Ctrl+Alt+T abre o terminal.");
    }
    Some(s)
}

/// Checagem sem tocar no sistema: formato, combinações reservadas,
/// conflitos conhecidos e atalhos repetidos.
pub fn validate(shortcuts: &Shortcuts, os: &str) -> Report {
    let mut report = Report::default();
    let parsed: Vec<(Action, Option<Shortcut>)> = Action::ALL
        .into_iter()
        .map(|a| {
            (
                a,
                validate_one(a, accelerator(shortcuts, a), os, &mut report),
            )
        })
        .collect();
    for (i, (action, s)) in parsed.iter().enumerate() {
        let Some(s) = s else { continue };
        if parsed[..i]
            .iter()
            .any(|(_, other)| other.as_ref() == Some(s))
        {
            report.error(*action, "Esse atalho já é usado por outra ação.");
        }
    }
    report
}

fn in_use_message(e: impl std::fmt::Display) -> String {
    format!("Outro programa já usa esse atalho ou o sistema recusou o registro ({e}).")
}

/// Atalhos registrados agora.
#[derive(Default)]
struct Active {
    translate: Option<Shortcut>,
    dictionary: Option<Shortcut>,
    check: Option<Shortcut>,
    /// Pausado enquanto o usuário grava um atalho novo nas configurações.
    paused: bool,
    /// Erros do último registro (ex.: atalho tomado por outro programa ao iniciar).
    status: Report,
}

impl Active {
    fn slot(&mut self, action: Action) -> &mut Option<Shortcut> {
        match action {
            Action::Translate => &mut self.translate,
            Action::Dictionary => &mut self.dictionary,
            Action::Check => &mut self.check,
        }
    }

    fn pairs(&self) -> impl Iterator<Item = (Action, Shortcut)> {
        [
            (Action::Translate, self.translate),
            (Action::Dictionary, self.dictionary),
            (Action::Check, self.check),
        ]
        .into_iter()
        .filter_map(|(a, s)| s.map(|s| (a, s)))
    }
}

/// Estado gerenciado pelo Tauri.
#[derive(Default)]
pub struct ShortcutState(Mutex<Active>);

/// Qual ação corresponde a um atalho disparado.
pub fn action_for<R: Runtime>(app: &AppHandle<R>, shortcut: &Shortcut) -> Option<Action> {
    let active = app.state::<ShortcutState>();
    let active = active.0.lock().unwrap();
    if active.paused {
        return None;
    }
    active.pairs().find(|(_, s)| s == shortcut).map(|(a, _)| a)
}

/// Erros do registro atual (para a tela de configurações).
pub fn status<R: Runtime>(app: &AppHandle<R>) -> Report {
    app.state::<ShortcutState>()
        .0
        .lock()
        .unwrap()
        .status
        .clone()
}

/// Testa se os atalhos podem ser registrados (sem trocar os atuais).
pub fn check_available<R: Runtime>(app: &AppHandle<R>, shortcuts: &Shortcuts) -> Report {
    let mut report = validate(shortcuts, std::env::consts::OS);
    if !report.is_ok() {
        return report;
    }
    let gs = app.global_shortcut();
    let state = app.state::<ShortcutState>();
    let active = state.0.lock().unwrap();
    for field in Action::ALL {
        let Ok(s) = parse(accelerator(shortcuts, field)) else {
            continue;
        };
        let ours = !active.paused && active.pairs().any(|(_, a)| a == s);
        if ours {
            continue;
        }
        match gs.register(s) {
            Ok(()) => {
                let _ = gs.unregister(s);
            }
            Err(e) => report.error(field, in_use_message(e)),
        }
    }
    report
}

/// Registra os atalhos novos no lugar dos atuais. Se algum falhar, volta
/// aos anteriores e devolve os erros.
pub fn apply<R: Runtime>(app: &AppHandle<R>, shortcuts: &Shortcuts) -> Result<(), Report> {
    let report = validate(shortcuts, std::env::consts::OS);
    if !report.is_ok() {
        return Err(report);
    }
    let mut wanted = Vec::new();
    for action in Action::ALL {
        let s = parse(accelerator(shortcuts, action)).map_err(|_| report.clone())?;
        wanted.push((action, s));
    }

    let gs = app.global_shortcut();
    let state = app.state::<ShortcutState>();
    let mut active = state.0.lock().unwrap();
    let previous: Vec<Shortcut> = active.pairs().map(|(_, s)| s).collect();
    if !active.paused {
        for s in &previous {
            let _ = gs.unregister(*s);
        }
    }

    let mut failed = Report::default();
    let mut registered = Vec::new();
    for &(field, s) in &wanted {
        match gs.register(s) {
            Ok(()) => registered.push(s),
            Err(e) => failed.error(field, in_use_message(e)),
        }
    }

    if !failed.is_ok() {
        for s in registered {
            let _ = gs.unregister(s);
        }
        if !active.paused {
            for s in previous {
                let _ = gs.register(s);
            }
        }
        return Err(failed);
    }

    if active.paused {
        for s in registered {
            let _ = gs.unregister(s);
        }
    }
    for (action, s) in wanted {
        *active.slot(action) = Some(s);
    }
    active.status = Report::default();
    Ok(())
}

/// Registro feito ao abrir o app. Se falhar, guarda os erros para a tela
/// de configurações e devolve `false`.
pub fn apply_at_startup<R: Runtime>(app: &AppHandle<R>, shortcuts: &Shortcuts) -> bool {
    match apply(app, shortcuts) {
        Ok(()) => true,
        Err(report) => {
            let state = app.state::<ShortcutState>();
            let mut active = state.0.lock().unwrap();
            // Guarda os atalhos que funcionaram, para não ficar sem nenhum.
            let gs = app.global_shortcut();
            for field in Action::ALL {
                let failed = report.errors.iter().any(|i| i.field == field);
                if failed {
                    continue;
                }
                if let Ok(s) = parse(accelerator(shortcuts, field))
                    && gs.register(s).is_ok()
                {
                    *active.slot(field) = Some(s);
                }
            }
            active.status = report;
            false
        }
    }
}

/// Desliga (ou religa) os atalhos enquanto o usuário grava um novo.
pub fn set_paused<R: Runtime>(app: &AppHandle<R>, paused: bool) {
    let gs = app.global_shortcut();
    let state = app.state::<ShortcutState>();
    let mut active = state.0.lock().unwrap();
    if active.paused == paused {
        return;
    }
    active.paused = paused;
    for (_, s) in active.pairs() {
        let _ = if paused {
            gs.unregister(s)
        } else {
            gs.register(s)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(t: &str, d: &str) -> Shortcuts {
        Shortcuts {
            translate: t.into(),
            dictionary: d.into(),
            check: "Ctrl+Alt+G".into(),
        }
    }

    // `CommandOrControl` vira Cmd (Super) quando os testes rodam no macOS,
    // então os testes que dependem dele usam o sistema em que rodam.
    const HOST: &str = std::env::consts::OS;

    #[test]
    fn defaults_are_valid_without_warnings_on_windows_and_macos() {
        let r = validate(&Shortcuts::default(), HOST);
        assert!(r.is_ok());
        if HOST == "linux" {
            // Ctrl+Alt+T abre o terminal no GNOME.
            assert_eq!(r.warnings.len(), 1);
            assert_eq!(r.warnings[0].field, Action::Translate);
        } else {
            assert_eq!(r.warnings, vec![]);
        }
    }

    #[test]
    fn invalid_and_bare_keys_are_errors() {
        let r = validate(&pair("Ctrl+Banana", "T"), "windows");
        assert_eq!(r.errors.len(), 2);
        let r = validate(&pair("Shift+T", "F8"), "windows");
        assert_eq!(r.errors.len(), 1);
        assert_eq!(r.errors[0].field, Action::Translate);
    }

    #[test]
    fn same_shortcut_twice_is_an_error_even_if_spelled_differently() {
        let r = validate(&pair("CommandOrControl+Alt+T", "CmdOrCtrl+Alt+T"), HOST);
        assert_eq!(r.errors.len(), 1);
        assert_eq!(r.errors[0].field, Action::Dictionary);
    }

    #[test]
    fn check_shortcut_cannot_repeat_the_others() {
        let mut s = pair("Ctrl+Alt+T", "Ctrl+Alt+D");
        s.check = "Ctrl+Alt+T".into();
        let r = validate(&s, "windows");
        assert_eq!(r.errors.len(), 1);
        assert_eq!(r.errors[0].field, Action::Check);
        s.check = "Banana".into();
        let r = validate(&s, "windows");
        assert_eq!(r.errors[0].field, Action::Check);
    }

    #[test]
    fn reserved_combinations_are_errors() {
        for acc in ["Ctrl+Alt+Delete", "Alt+F4", "Alt+Tab", "Super+L"] {
            let r = validate(&pair(acc, "Ctrl+Alt+D"), "windows");
            assert!(!r.is_ok(), "{acc} deveria ser recusado");
        }
    }

    #[test]
    fn common_conflicts_are_warnings() {
        let r = validate(&pair("Ctrl+C", "Ctrl+Alt+2"), "windows");
        assert!(r.is_ok());
        assert_eq!(r.warnings.len(), 2);
        let r = validate(&pair("Super+T", "Ctrl+Alt+D"), "windows");
        assert_eq!(r.warnings.len(), 1);
    }
}
