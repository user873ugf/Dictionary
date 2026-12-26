//! Conversa com a acessibilidade do Linux (AT-SPI) pelo D-Bus: só as chamadas
//! que o leitor usa.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::{DynamicType, OwnedObjectPath, OwnedValue, Type, Value};

use crate::Rect;
use crate::reader::Signal;

const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const TEXT: &str = "org.a11y.atspi.Text";
const HYPERTEXT: &str = "org.a11y.atspi.Hypertext";
const HYPERLINK: &str = "org.a11y.atspi.Hyperlink";
const COMPONENT: &str = "org.a11y.atspi.Component";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const REGISTRY: &str = "org.a11y.atspi.Registry";
const DBUS: &str = "org.freedesktop.DBus";
const DBUS_PATH: &str = "/org/freedesktop/DBus";

/// Um programa ocupado não pode travar o corretor.
const CALL_TIMEOUT: Duration = Duration::from_millis(1500);

/// De onde o programa conta as posições. No Wayland nenhum programa sabe onde
/// está na tela, então `Screen` também conta do canto da janela. Os dois
/// existem porque cada programa acerta só em um: o Chromium, por exemplo,
/// responde o texto em `Window` contando do canto da página.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Screen = 0,
    Window = 1,
}

/// Papéis e estados do AT-SPI (`atspi-constants.h`).
pub mod role {
    pub const COMBO_BOX: u32 = 11;
    pub const DIALOG: u32 = 16;
    pub const FRAME: u32 = 23;
    pub const LIST_ITEM: u32 = 32;
    pub const PASSWORD: u32 = 40;
    pub const TABLE_CELL: u32 = 56;
    pub const TERMINAL: u32 = 60;
    pub const TEXT: u32 = 61;
    pub const WINDOW: u32 = 69;
    pub const PARAGRAPH: u32 = 73;
    pub const ENTRY: u32 = 79;
    pub const DOCUMENT_FRAME: u32 = 82;
    pub const HEADING: u32 = 83;
    pub const SECTION: u32 = 85;
    pub const DOCUMENT_TEXT: u32 = 94;
    pub const DOCUMENT_WEB: u32 = 95;
    pub const BLOCK_QUOTE: u32 = 105;
}

pub mod state {
    pub const ACTIVE: u32 = 1;
    pub const EDITABLE: u32 = 7;
    pub const FOCUSED: u32 = 12;
    pub const SHOWING: u32 = 25;
}

/// Endereço de um elemento: a conexão do programa e o caminho dentro dele.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Node {
    pub owner: String,
    pub path: OwnedObjectPath,
}

/// Estados de um elemento, um bit por estado.
#[derive(Debug, Clone, Copy, Default)]
pub struct States(u64);

impl States {
    pub fn has(self, state: u32) -> bool {
        self.0 >> state & 1 == 1
    }
}

pub struct Atspi {
    bus: Connection,
    /// Conexão só para os eventos: assim o texto que vem neles nunca se
    /// mistura com as respostas, e fechá-la encerra a thread que os ouve.
    events: Connection,
    /// Regras do programa que está sendo acompanhado.
    watched: Vec<String>,
    /// Falso quando o leitor é descartado de propósito.
    alive: Arc<AtomicBool>,
}

/// Endereço do barramento da acessibilidade, já ligada: os programas só
/// montam a árvore quando alguém pede.
fn accessibility_bus() -> zbus::Result<String> {
    let session = Connection::session()?;
    session.call_method(
        Some("org.a11y.Bus"),
        "/org/a11y/bus",
        Some(PROPERTIES),
        "Set",
        &("org.a11y.Status", "IsEnabled", Value::from(true)),
    )?;
    session
        .call_method(
            Some("org.a11y.Bus"),
            "/org/a11y/bus",
            Some("org.a11y.Bus"),
            "GetAddress",
            &(),
        )?
        .body()
        .deserialize()
}

impl Atspi {
    pub fn connect(signals: Sender<Signal>) -> zbus::Result<Atspi> {
        let address = accessibility_bus()?;
        let open = || {
            Builder::address(address.as_str())?
                .method_timeout(CALL_TIMEOUT)
                .build()
        };
        let atspi = Atspi {
            bus: open()?,
            events: open()?,
            watched: Vec::new(),
            alive: Arc::new(AtomicBool::new(true)),
        };
        // Os programas só mandam os eventos que alguém registrou.
        for event in [
            "object:state-changed:focused",
            "object:text-changed",
            "object:text-caret-moved",
        ] {
            atspi.events.call_method(
                Some(REGISTRY),
                "/org/a11y/atspi/registry",
                Some(REGISTRY),
                "RegisterEvent",
                &(event,),
            )?;
        }
        atspi.listen(signals);
        atspi.match_rule(
            "AddMatch",
            "type='signal',interface='org.a11y.atspi.Event.Object',member='StateChanged',arg0='focused'",
        )?;
        Ok(atspi)
    }

    fn listen(&self, signals: Sender<Signal>) {
        let messages = MessageIterator::from(&self.events);
        let alive = self.alive.clone();
        std::thread::spawn(move || {
            for message in messages.flatten() {
                let header = message.header();
                let (Some(member), Some(path)) = (header.member(), header.path()) else {
                    continue;
                };
                let signal = match member.as_str() {
                    "StateChanged" => {
                        let focused = state_change(&message.body())
                            .is_some_and(|(name, on)| name == "focused" && on == 1);
                        let Some(owner) = header.sender().filter(|_| focused) else {
                            continue;
                        };
                        Signal::Focus(Node {
                            owner: owner.to_string(),
                            path: path.to_owned().into(),
                        })
                    }
                    // O corpo destes traz o trecho digitado. Ele não é lido: só
                    // interessa saber que o texto mudou.
                    "TextChanged" | "TextCaretMoved" => Signal::Text(path.to_string()),
                    _ => continue,
                };
                if signals.send(signal).is_err() {
                    return;
                }
            }
            if alive.load(Ordering::Relaxed) {
                let _ = signals.send(Signal::Closed);
            }
        });
    }

    fn match_rule(&self, method: &str, rule: &str) -> zbus::Result<()> {
        self.events
            .call_method(Some(DBUS), DBUS_PATH, Some(DBUS), method, &(rule,))
            .map(drop)
    }

    /// Recebe os avisos de texto e de cursor só do programa `owner` (`None`:
    /// de nenhum). O barramento entrega os eventos a quem os pede, então o que
    /// é digitado nos outros programas nem chega a este processo.
    pub fn watch(&mut self, owner: Option<&str>) {
        let rules: Vec<String> = owner
            .iter()
            .flat_map(|owner| {
                ["TextChanged", "TextCaretMoved"].map(|member| {
                    format!(
                        "type='signal',sender='{owner}',interface='org.a11y.atspi.Event.Object',member='{member}'"
                    )
                })
            })
            .collect();
        if rules == self.watched {
            return;
        }
        for rule in std::mem::take(&mut self.watched) {
            let _ = self.match_rule("RemoveMatch", &rule);
        }
        for rule in &rules {
            let _ = self.match_rule("AddMatch", rule);
        }
        self.watched = rules;
    }

    fn call<B, R>(&self, node: &Node, interface: &str, method: &str, body: &B) -> zbus::Result<R>
    where
        B: Serialize + DynamicType,
        R: DeserializeOwned + Type,
    {
        self.bus
            .call_method(
                Some(node.owner.as_str()),
                node.path.as_str(),
                Some(interface),
                method,
                body,
            )?
            .body()
            .deserialize()
    }

    fn property(&self, node: &Node, interface: &str, name: &str) -> zbus::Result<OwnedValue> {
        self.call(node, PROPERTIES, "Get", &(interface, name))
    }

    pub fn apps(&self) -> Vec<Node> {
        self.children(&root(REGISTRY))
    }

    pub fn children(&self, node: &Node) -> Vec<Node> {
        self.call::<_, Vec<(String, OwnedObjectPath)>>(node, ACCESSIBLE, "GetChildren", &())
            .unwrap_or_default()
            .into_iter()
            .map(|(owner, path)| Node { owner, path })
            .collect()
    }

    /// Os elementos que ocupam os `markers` marcadores do texto (veja
    /// [`crate::text::OBJECT`]), na ordem. O Chromium também lista como filhos
    /// os pedaços de texto que já estão no próprio elemento: ler todos
    /// repetiria palavras.
    pub fn embedded(&self, node: &Node, markers: usize) -> Vec<Node> {
        let children = self.children(node);
        if children.len() <= markers {
            return children;
        }
        let total: i32 = self
            .call(node, HYPERTEXT, "GetNLinks", &())
            .unwrap_or_default();
        let links: Vec<Node> = (0..total)
            .filter_map(|i| {
                let (owner, path): (String, OwnedObjectPath) =
                    self.call(node, HYPERTEXT, "GetLink", &(i,)).ok()?;
                let (owner, path): (String, OwnedObjectPath) = self
                    .call(&Node { owner, path }, HYPERLINK, "GetObject", &(0i32,))
                    .ok()?;
                Some(Node { owner, path })
            })
            .collect();
        if links.is_empty() { children } else { links }
    }

    pub fn states(&self, node: &Node) -> States {
        let parts: Vec<u32> = self
            .call(node, ACCESSIBLE, "GetState", &())
            .unwrap_or_default();
        let part = |i: usize| u64::from(parts.get(i).copied().unwrap_or(0));
        States(part(0) | part(1) << 32)
    }

    pub fn role(&self, node: &Node) -> Option<u32> {
        self.call(node, ACCESSIBLE, "GetRole", &()).ok()
    }

    pub fn parent(&self, node: &Node) -> Option<Node> {
        let parent = self.property(node, ACCESSIBLE, "Parent").ok()?;
        let (owner, path) = <(String, OwnedObjectPath)>::try_from(parent).ok()?;
        Some(Node { owner, path })
    }

    /// Nome do elemento (o rótulo do campo ou o título da página, não o texto).
    pub fn name(&self, node: &Node) -> String {
        self.label(node, "Name")
    }

    pub fn description(&self, node: &Node) -> String {
        self.label(node, "Description")
    }

    fn label(&self, node: &Node, property: &str) -> String {
        self.property(node, ACCESSIBLE, property)
            .ok()
            .and_then(|v| String::try_from(v).ok())
            .unwrap_or_default()
    }

    /// Atributos do elemento ("id", "placeholder-text", "text-input-type"…).
    pub fn attributes(&self, node: &Node) -> HashMap<String, String> {
        self.call(node, ACCESSIBLE, "GetAttributes", &())
            .unwrap_or_default()
    }

    pub fn app_name(&self, owner: &str) -> String {
        self.name(&root(owner))
    }

    pub fn pid(&self, owner: &str) -> Option<u32> {
        self.bus
            .call_method(
                Some(DBUS),
                DBUS_PATH,
                Some(DBUS),
                "GetConnectionUnixProcessID",
                &(owner,),
            )
            .ok()?
            .body()
            .deserialize()
            .ok()
    }

    /// Tamanho do texto do elemento, em caracteres. `None` se ele não tem
    /// texto.
    pub fn length(&self, node: &Node) -> Option<usize> {
        let count: i32 = self
            .property(node, TEXT, "CharacterCount")
            .ok()?
            .try_into()
            .ok()?;
        Some(count.max(0) as usize)
    }

    pub fn text(&self, node: &Node) -> Option<String> {
        self.call(node, TEXT, "GetText", &(0i32, -1i32)).ok()
    }

    /// Posição de um trecho do texto (início e fim em caracteres).
    pub fn range_extents(
        &self,
        node: &Node,
        start: usize,
        end: usize,
        origin: Origin,
    ) -> Option<Rect> {
        let (start, end) = (start as i32, end as i32);
        let range = self
            .call(node, TEXT, "GetRangeExtents", &(start, end, origin as u32))
            .map(rect)
            .ok()?;
        if end - start == 1 {
            return Some(range);
        }
        // O GTK 4 devolve só a largura do primeiro caractere: completa com o
        // último, se ele estiver na mesma linha.
        let last = self
            .call(node, TEXT, "GetCharacterExtents", &(end - 1, origin as u32))
            .map(rect);
        Some(match last {
            Ok(last) if !last.is_empty() && last.same_line(&range) => range.union(&last),
            _ => range,
        })
    }

    pub fn extents(&self, node: &Node, origin: Origin) -> Option<Rect> {
        self.call::<_, ((i32, i32, i32, i32),)>(node, COMPONENT, "GetExtents", &(origin as u32,))
            .ok()
            .map(|r| rect(r.0))
    }
}

impl Drop for Atspi {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
        let _ = self.events.clone().close();
        let _ = self.bus.clone().close();
    }
}

fn rect((left, top, width, height): (i32, i32, i32, i32)) -> Rect {
    Rect {
        left,
        top,
        width,
        height,
    }
}

fn root(owner: &str) -> Node {
    Node {
        owner: owner.to_string(),
        path: OwnedObjectPath::try_from("/org/a11y/atspi/accessible/root")
            .expect("caminho fixo válido"),
    }
}

/// Os dois primeiros campos do evento: o nome do estado e se ele ligou. O
/// último campo muda de tipo com o programa (GTK e Chromium mandam um
/// dicionário, o Qt manda o endereço do elemento).
fn state_change(body: &zbus::message::Body) -> Option<(String, i32)> {
    type Dictionary = HashMap<String, OwnedValue>;
    type Address = (String, OwnedObjectPath);
    body.deserialize::<(String, i32, i32, OwnedValue, Dictionary)>()
        .map(|e| (e.0, e.1))
        .or_else(|_| {
            body.deserialize::<(String, i32, i32, OwnedValue, Address)>()
                .map(|e| (e.0, e.1))
        })
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event<C: Serialize + DynamicType>(body: &C) -> zbus::Message {
        zbus::Message::signal("/a", "org.a11y.atspi.Event.Object", "StateChanged")
            .unwrap()
            .build(body)
            .unwrap()
    }

    #[test]
    fn focus_event_in_both_formats() {
        let expected = Some(("focused".to_string(), 1));
        let empty: HashMap<String, Value> = HashMap::new();
        let gtk = event(&("focused", 1i32, 0i32, Value::from(0i32), empty));
        assert_eq!(state_change(&gtk.body()), expected);
        let address = (":1.5", root(":1.5").path);
        let qt = event(&("focused", 1i32, 0i32, Value::from(0i32), address));
        assert_eq!(state_change(&qt.body()), expected);
    }
}
