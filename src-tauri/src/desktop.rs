//! Ligação do app com o Hyprland: ouve os eventos dele e os entrega a quem
//! precisa (atalhos, corretor no PC inteiro, popup e balão).
//!
//! O que o app põe na configuração em uso (atalhos, regras das janelinhas) vale
//! só até ela ser recarregada, então é posto de novo a cada recarga.

use std::time::Duration;

use hypr::{Hyprland, Monitor};
use tauri::{AppHandle, Manager};

use crate::shortcuts::Action;
use crate::{balloon, capture, monitor, plugin, popup, shortcuts};

/// Prefixo dos eventos que os atalhos mandam ("dicionario:traduzir").
pub const EVENT_PREFIX: &str = "dicionario:";
const CLICK: &str = "clique";

/// Namespaces das janelinhas, para a regra sem animação.
pub const POPUP_NAMESPACE: &str = "dicionario-popup";
pub const BALLOON_NAMESPACE: &str = "dicionario-balao";

/// Sessão do Hyprland em que o app roda (`None` em outro compositor).
pub struct Desktop(Option<Hyprland>);

impl Default for Desktop {
    fn default() -> Self {
        Desktop(Hyprland::current())
    }
}

pub fn hyprland(app: &AppHandle) -> Option<Hyprland> {
    app.state::<Desktop>().0.clone()
}

/// Retângulo em pixels lógicos.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Área do monitor sem as barras.
pub fn work_area(monitor: &Monitor) -> Area {
    let (width, height) = monitor.logical_size();
    let [left, top, right, bottom] = monitor.reserved;
    Area {
        x: f64::from(monitor.x + left),
        y: f64::from(monitor.y + top),
        width: f64::from(width - left - right),
        height: f64::from(height - top - bottom),
    }
}

/// Monitor em que o ponto está, ou o primeiro.
pub fn monitor_at(hypr: &Hyprland, x: i32, y: i32) -> Option<Monitor> {
    let monitors = hypr.monitors().ok()?;
    let found = monitors.iter().position(|m| m.contains(x, y)).unwrap_or(0);
    monitors.into_iter().nth(found)
}

pub fn start(app: &AppHandle) {
    let Some(hypr) = hyprland(app) else {
        return;
    };
    let app = app.clone();
    std::thread::Builder::new()
        .name("hyprland".into())
        .spawn(move || {
            add_rules(&hypr);
            loop {
                match hypr.events() {
                    Ok(events) => events.for_each(|(name, data)| dispatch(&app, &name, &data)),
                    Err(e) => eprintln!("eventos do Hyprland: {e}"),
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        })
        .ok();
}

fn dispatch(app: &AppHandle, name: &str, data: &str) {
    match name {
        "activewindowv2" | "closewindow" => monitor::wake(app),
        "configreloaded" => {
            if let Some(hypr) = hyprland(app) {
                add_rules(&hypr);
            }
            shortcuts::reapply(app);
            if popup::is_visible(app) || balloon::is_visible(app) {
                watch_clicks(app, true);
            }
        }
        "custom" => match data.strip_prefix(EVENT_PREFIX) {
            Some(CLICK) => clicked(app),
            Some(id) => {
                if let Some(action) = Action::from_id(id) {
                    capture::trigger(app, action);
                }
            }
            None => {}
        },
        plugin::EVENT => {
            if let Some(event) = plugin::parse_event(data) {
                monitor::plugin_event(app, event);
            }
        }
        _ => {}
    }
}

/// As janelinhas aparecem prontas no lugar, sem deslizar pela tela.
fn add_rules(hypr: &Hyprland) {
    let rule = format!(
        r#"hl.layer_rule({{ name = "dicionario", match = {{ namespace = "^({POPUP_NAMESPACE}|{BALLOON_NAMESPACE})$" }}, no_anim = true }})"#
    );
    if let Err(e) = hypr.eval(&rule) {
        eprintln!("regra das janelas do Dicionário: {e}");
    }
}

/// Avisa dos cliques em qualquer lugar enquanto o popup ou o balão está
/// aberto, para fechá-lo num clique fora. O clique continua chegando ao
/// programa.
pub fn watch_clicks(app: &AppHandle, on: bool) {
    let Some(hypr) = hyprland(app) else {
        return;
    };
    let mut lua = String::from(
        "if dicionario_clique then dicionario_clique:remove() dicionario_clique = nil end",
    );
    if on {
        lua.push_str(&format!(
            r#" dicionario_clique = hl.bind("mouse:272", hl.dsp.event("{EVENT_PREFIX}{CLICK}"), {{ non_consuming = true, ignore_mods = true, description = "{}clique fora do popup" }})"#,
            shortcuts::DESCRIPTION_PREFIX
        ));
    }
    if let Err(e) = hypr.eval(&lua) {
        eprintln!("clique fora do popup: {e}");
    }
}

fn clicked(app: &AppHandle) {
    let Some(at) = hyprland(app).and_then(|h| h.cursor().ok()) else {
        return;
    };
    popup::clicked_at(app, at);
    balloon::clicked_at(app, at);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_are_out_of_the_work_area() {
        let monitor = Monitor {
            x: 1920,
            width: 2560,
            height: 1440,
            scale: 1.6,
            reserved: [0, 30, 0, 10],
            ..Monitor::default()
        };
        assert_eq!(
            work_area(&monitor),
            Area {
                x: 1920.0,
                y: 30.0,
                width: 1600.0,
                height: 860.0
            }
        );
    }
}
