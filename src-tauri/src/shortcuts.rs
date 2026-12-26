//! Atalhos globais: validação, aviso de conflitos e registro no Hyprland.
//!
//! No Wayland um programa não registra atalhos sozinho. O app os põe na
//! configuração do Hyprland que está em uso (sem mexer no arquivo do usuário), e
//! o Hyprland avisa o app por um evento quando um deles é apertado.

use std::sync::Mutex;

use hypr::{Bind, Hyprland, lua_string};
use keyboard_types::{Code, Modifiers};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::desktop::{self, EVENT_PREFIX};
use crate::settings::Shortcuts;

/// Começo da descrição dos atalhos do app, para reconhecê-los na lista do
/// Hyprland.
pub const DESCRIPTION_PREFIX: &str = "Dicionário: ";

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

    /// Nome no evento do Hyprland e na linha de comando (`dicionario
    /// --traduzir`).
    pub fn id(self) -> &'static str {
        match self {
            Action::Translate => "traduzir",
            Action::Dictionary => "dicionario",
            Action::Check => "corrigir",
        }
    }

    pub fn from_id(id: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.id() == id)
    }

    fn description(self) -> &'static str {
        match self {
            Action::Translate => "traduzir a seleção",
            Action::Dictionary => "procurar a seleção",
            Action::Check => "corrigir a seleção",
        }
    }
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

/// Uma tecla com os modificadores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    mods: Modifiers,
    key: Code,
}

/// Lê "CommandOrControl+Alt+T": os modificadores e, no fim, uma tecla.
pub fn parse(accelerator: &str) -> Result<Shortcut, String> {
    parse_parts(accelerator).ok_or_else(|| format!("\"{accelerator}\" não é um atalho válido."))
}

fn parse_parts(accelerator: &str) -> Option<Shortcut> {
    let mut parts: Vec<&str> = accelerator.split('+').map(str::trim).collect();
    let name = parts.pop()?;
    let mut mods = Modifiers::empty();
    for part in parts {
        mods |= match part.to_lowercase().as_str() {
            "commandorcontrol" | "cmdorctrl" | "control" | "ctrl" => Modifiers::CONTROL,
            "alt" | "option" => Modifiers::ALT,
            "shift" => Modifiers::SHIFT,
            "super" | "command" | "cmd" => Modifiers::SUPER,
            _ => return None,
        };
    }
    // "T" e "1" valem por "KeyT" e "Digit1".
    let mut chars = name.chars();
    let code = match (chars.next()?, chars.next()) {
        (c, None) if c.is_ascii_alphabetic() => format!("Key{}", c.to_ascii_uppercase()),
        (c, None) if c.is_ascii_digit() => format!("Digit{c}"),
        _ => name.to_string(),
    };
    let key = code.parse::<Code>().ok()?;
    Some(Shortcut { mods, key }).filter(|s| key_name(s.key).is_some())
}

/// A tecla como o Hyprland a chama. Letras, números e teclas com nome vão pelo
/// nome; os sinais, pela posição no teclado, que muda com o layout.
fn key_name(code: Code) -> Option<String> {
    let name = code.to_string();
    if let Some(c) = name.strip_prefix("Key").or(name.strip_prefix("Digit")) {
        return Some(c.to_string());
    }
    if is_function_key(code) {
        return Some(name);
    }
    let named = match code {
        Code::Space => "space",
        Code::Enter => "Return",
        Code::Tab => "Tab",
        Code::Escape => "Escape",
        Code::Backspace => "BackSpace",
        Code::Delete => "Delete",
        Code::Insert => "Insert",
        Code::Home => "Home",
        Code::End => "End",
        Code::PageUp => "Prior",
        Code::PageDown => "Next",
        Code::ArrowLeft => "Left",
        Code::ArrowRight => "Right",
        Code::ArrowUp => "Up",
        Code::ArrowDown => "Down",
        Code::PrintScreen => "Print",
        Code::Pause => "Pause",
        Code::Minus => "code:20",
        Code::Equal => "code:21",
        Code::BracketLeft => "code:34",
        Code::BracketRight => "code:35",
        Code::Semicolon => "code:47",
        Code::Quote => "code:48",
        Code::Backquote => "code:49",
        Code::Backslash => "code:51",
        Code::Comma => "code:59",
        Code::Period => "code:60",
        Code::Slash => "code:61",
        Code::IntlBackslash => "code:94",
        Code::IntlRo => "code:97",
        _ => return None,
    };
    Some(named.to_string())
}

impl Shortcut {
    /// "CTRL + ALT + T", para o `hl.bind`.
    fn hyprland_keys(&self) -> String {
        let mut parts = Vec::new();
        for (flag, name) in [
            (Modifiers::SUPER, "SUPER"),
            (Modifiers::CONTROL, "CTRL"),
            (Modifiers::ALT, "ALT"),
            (Modifiers::SHIFT, "SHIFT"),
        ] {
            if self.mods.contains(flag) {
                parts.push(name.to_string());
            }
        }
        parts.extend(key_name(self.key));
        parts.join(" + ")
    }

    /// Modificadores como o Hyprland os conta.
    fn modmask(&self) -> u32 {
        [
            (Modifiers::SHIFT, 1),
            (Modifiers::CONTROL, 4),
            (Modifiers::ALT, 8),
            (Modifiers::SUPER, 64),
        ]
        .into_iter()
        .filter(|(flag, _)| self.mods.contains(*flag))
        .map(|(_, bit)| bit)
        .sum()
    }

    fn same_as(&self, bind: &Bind) -> bool {
        let Some(name) = key_name(self.key) else {
            return false;
        };
        let key = match name.strip_prefix("code:") {
            Some(code) => bind.keycode.to_string() == code,
            None => bind.key.eq_ignore_ascii_case(&name),
        };
        key && bind.modmask == self.modmask() && bind.submap.is_empty()
    }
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

/// Checa um atalho sozinho.
fn validate_one(field: Action, accelerator: &str, report: &mut Report) -> Option<Shortcut> {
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
            "Use Ctrl, Alt ou Super junto com a tecla, senão o atalho atrapalha a digitação.",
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
    if s.mods == Modifiers::CONTROL | Modifiers::ALT && is_abnt2_altgr_key(s.key) {
        report.warning(
            field,
            "No teclado ABNT2, Ctrl+Alt com essa tecla equivale a AltGr e digita um símbolo \
             (¹, ², /, ?, °…). O atalho vai impedir de digitá-lo.",
        );
    }
    Some(s)
}

/// Checagem sem tocar no sistema: formato, combinações reservadas,
/// conflitos conhecidos e atalhos repetidos.
pub fn validate(shortcuts: &Shortcuts) -> Report {
    let mut report = Report::default();
    let parsed: Vec<(Action, Option<Shortcut>)> = Action::ALL
        .into_iter()
        .map(|a| (a, validate_one(a, accelerator(shortcuts, a), &mut report)))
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

/// Conflitos com os atalhos que o Hyprland já tem (sem contar os do app).
fn conflicts(shortcuts: &Shortcuts, binds: &[Bind]) -> Report {
    let mut report = Report::default();
    for action in Action::ALL {
        let Ok(shortcut) = parse(accelerator(shortcuts, action)) else {
            continue;
        };
        let taken = binds
            .iter()
            .find(|b| !b.description.starts_with(DESCRIPTION_PREFIX) && shortcut.same_as(b));
        if let Some(bind) = taken {
            let what = if bind.description.is_empty() {
                String::new()
            } else {
                format!(" (\"{}\")", bind.description)
            };
            report.error(
                action,
                format!("O seu Hyprland já usa esse atalho para outra coisa{what}."),
            );
        }
    }
    report
}

/// Código Lua que troca os atalhos do app pelos novos.
fn bind_code(wanted: &[(Action, Shortcut)]) -> String {
    let mut lua = String::from(
        "for _, atalho in ipairs(dicionario_atalhos or {}) do atalho:remove() end dicionario_atalhos = {}",
    );
    for (action, shortcut) in wanted {
        lua.push_str(&format!(
            " table.insert(dicionario_atalhos, hl.bind({}, hl.dsp.event({}), {{ description = {} }}))",
            lua_string(&shortcut.hyprland_keys()),
            lua_string(&format!("{EVENT_PREFIX}{}", action.id())),
            lua_string(&format!("{DESCRIPTION_PREFIX}{}", action.description())),
        ));
    }
    lua
}

/// Atalhos em uso.
#[derive(Default)]
struct Active {
    shortcuts: Vec<(Action, Shortcut)>,
    /// Pausado enquanto o usuário grava um atalho novo nas configurações.
    paused: bool,
    /// Erros do registro feito ao abrir o app.
    status: Report,
}

impl Active {
    /// Põe no Hyprland o que está aqui.
    fn send(&self, hypr: &Hyprland) -> Result<(), String> {
        hypr.eval(&bind_code(if self.paused { &[] } else { &self.shortcuts }))
    }
}

/// Estado gerenciado pelo Tauri.
#[derive(Default)]
pub struct ShortcutState(Mutex<Active>);

/// Erros do registro atual (para a tela de configurações).
pub fn status(app: &AppHandle) -> Report {
    app.state::<ShortcutState>()
        .0
        .lock()
        .unwrap()
        .status
        .clone()
}

/// Confere os atalhos sem trocar os atuais.
pub fn check_available(app: &AppHandle, shortcuts: &Shortcuts) -> Report {
    let mut report = validate(shortcuts);
    if report.is_ok()
        && let Some(binds) = desktop::hyprland(app).and_then(|h| h.binds().ok())
    {
        report.errors = conflicts(shortcuts, &binds).errors;
    }
    report
}

/// Troca os atalhos atuais pelos novos. Se houver conflito, nada muda.
pub fn apply(app: &AppHandle, shortcuts: &Shortcuts) -> Result<(), Report> {
    let report = check_available(app, shortcuts);
    if !report.is_ok() {
        return Err(report);
    }
    set(app, shortcuts, Report::default())
}

/// Registra os atalhos que não têm erro em `status`.
fn set(app: &AppHandle, shortcuts: &Shortcuts, status: Report) -> Result<(), Report> {
    let state = app.state::<ShortcutState>();
    let mut active = state.0.lock().unwrap();
    let wanted = Action::ALL
        .into_iter()
        .filter(|a| !status.errors.iter().any(|i| i.field == *a))
        .filter_map(|a| Some((a, parse(accelerator(shortcuts, a)).ok()?)))
        .collect();
    let previous = std::mem::replace(&mut active.shortcuts, wanted);
    if let Some(hypr) = desktop::hyprland(app)
        && let Err(e) = active.send(&hypr)
    {
        active.shortcuts = previous;
        let _ = active.send(&hypr);
        let mut report = Report::default();
        report.error(
            Action::Translate,
            format!("O Hyprland recusou os atalhos: {e}"),
        );
        active.status = report.clone();
        return Err(report);
    }
    active.status = status;
    Ok(())
}

/// Registro feito ao abrir o app. Se algum atalho tiver problema, registra os
/// outros, guarda os erros para a tela de configurações e devolve `false`.
pub fn apply_at_startup(app: &AppHandle, shortcuts: &Shortcuts) -> bool {
    let report = check_available(app, shortcuts);
    let ok = report.is_ok();
    set(app, shortcuts, if ok { Report::default() } else { report }).is_ok() && ok
}

/// A configuração do Hyprland foi recarregada, e os atalhos sumiram dela.
pub fn reapply(app: &AppHandle) {
    let state = app.state::<ShortcutState>();
    let active = state.0.lock().unwrap();
    if let Some(hypr) = desktop::hyprland(app)
        // Logo depois de recarregar o Hyprland pode demorar a responder.
        && let Err(e) = active.send(&hypr).or_else(|_| active.send(&hypr))
    {
        eprintln!("atalhos: {e}");
    }
}

/// Desliga (ou religa) os atalhos enquanto o usuário grava um novo.
pub fn set_paused(app: &AppHandle, paused: bool) {
    let state = app.state::<ShortcutState>();
    let changed = {
        let mut active = state.0.lock().unwrap();
        std::mem::replace(&mut active.paused, paused) != paused
    };
    if changed {
        reapply(app);
    }
}

/// Tira os atalhos do Hyprland, ao fechar o app.
pub fn shutdown(app: &AppHandle) {
    if let Some(hypr) = desktop::hyprland(app) {
        let _ = hypr.eval(&bind_code(&[]));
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

    #[test]
    fn defaults_are_valid_without_warnings() {
        let r = validate(&Shortcuts::default());
        assert!(r.is_ok());
        assert_eq!(r.warnings, vec![]);
    }

    #[test]
    fn invalid_and_bare_keys_are_errors() {
        let r = validate(&pair("Ctrl+Banana", "T"));
        assert_eq!(r.errors.len(), 2);
        let r = validate(&pair("Shift+T", "F8"));
        assert_eq!(r.errors.len(), 1);
        assert_eq!(r.errors[0].field, Action::Translate);
    }

    #[test]
    fn same_shortcut_twice_is_an_error_even_if_spelled_differently() {
        let r = validate(&pair("CommandOrControl+Alt+T", "CmdOrCtrl+Alt+T"));
        assert_eq!(r.errors.len(), 1);
        assert_eq!(r.errors[0].field, Action::Dictionary);
    }

    #[test]
    fn check_shortcut_cannot_repeat_the_others() {
        let mut s = pair("Ctrl+Alt+T", "Ctrl+Alt+D");
        s.check = "Ctrl+Alt+T".into();
        let r = validate(&s);
        assert_eq!(r.errors.len(), 1);
        assert_eq!(r.errors[0].field, Action::Check);
        s.check = "Banana".into();
        let r = validate(&s);
        assert_eq!(r.errors[0].field, Action::Check);
    }

    #[test]
    fn reserved_combinations_are_errors() {
        for acc in ["Ctrl+Alt+Delete", "Alt+F4", "Alt+Tab", "Super+L"] {
            let r = validate(&pair(acc, "Ctrl+Alt+D"));
            assert!(!r.is_ok(), "{acc} deveria ser recusado");
        }
    }

    #[test]
    fn common_conflicts_are_warnings() {
        let r = validate(&pair("Ctrl+C", "Ctrl+Alt+2"));
        assert!(r.is_ok());
        assert_eq!(r.warnings.len(), 2);
    }

    #[test]
    fn keys_in_the_hyprland_way() {
        let keys = |a: &str| parse(a).unwrap().hyprland_keys();
        assert_eq!(keys("CommandOrControl+Alt+T"), "CTRL + ALT + T");
        assert_eq!(keys("Super+Shift+1"), "SUPER + SHIFT + 1");
        assert_eq!(keys("Alt+F8"), "ALT + F8");
        assert_eq!(keys("Ctrl+Alt+ArrowUp"), "CTRL + ALT + Up");
        assert_eq!(keys("Ctrl+Alt+Comma"), "CTRL + ALT + code:59");
        assert!(parse("Ctrl+").is_err());
        assert!(parse("T+Ctrl").is_err());
        assert!(parse("Ctrl+VolumeUp").is_err());
    }

    #[test]
    fn binds_carry_the_event_of_each_action() {
        let lua = bind_code(&[(Action::Translate, parse("Ctrl+Alt+T").unwrap())]);
        assert!(lua.contains(
            r#"hl.bind("CTRL + ALT + T", hl.dsp.event("dicionario:traduzir"), { description = "Dicionário: traduzir a seleção" })"#
        ));
        for action in Action::ALL {
            assert_eq!(Action::from_id(action.id()), Some(action));
        }
    }

    #[test]
    fn the_users_own_binds_are_conflicts() {
        let bind = |modmask, key: &str, keycode, description: &str| Bind {
            modmask,
            key: key.into(),
            keycode,
            submap: String::new(),
            description: description.into(),
        };
        let mut s = pair("Ctrl+Alt+T", "Ctrl+Alt+D");
        s.check = "Ctrl+Alt+Comma".into();
        let binds = [
            bind(12, "t", 0, "Terminal"),
            bind(64, "D", 0, ""),
            bind(12, "D", 0, "Dicionário: procurar a seleção"),
            bind(12, "", 59, ""),
        ];
        let r = conflicts(&s, &binds);
        assert_eq!(r.errors.len(), 2);
        assert_eq!(r.errors[0].field, Action::Translate);
        assert!(r.errors[0].message.contains("Terminal"));
        assert_eq!(r.errors[1].field, Action::Check);
    }
}
