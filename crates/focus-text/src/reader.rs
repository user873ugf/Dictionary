//! O leitor: acha o campo em foco na janela ativa, confere se ele pode ser
//! lido e só então pede o texto.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use hypr::{Hyprland, Window};

use crate::atspi::{Atspi, Node, Origin, role, state};
use crate::owner::{Owner, is_ancestor};
use crate::text::{self, Assembly, OBJECT, Segment};
use crate::{
    AppInfo, DEFAULT_EXCLUDED_APPS, Field, FieldKey, Focus, Located, Policy, Rect, Skip,
    is_excluded_owner, is_sensitive_name, is_terminal, looks_like_address, text_hash,
};

/// Elementos visitados ao procurar o foco ou juntar o texto.
const MAX_NODES: usize = 3000;
/// Níveis do campo até a janela.
const MAX_DEPTH: usize = 200;
/// Procurar o foco percorre a janela toda: só algumas vezes, com intervalo. Um
/// clique num campo avisa o foco sem precisar procurar.
const SEARCH_INTERVAL: Duration = Duration::from_secs(2);
const MAX_SEARCHES: u32 = 4;
/// Fim da classe da barra de endereço: `OmniboxViewViews` no Chromium,
/// `BraveOmniboxViewViews` no Brave.
const ADDRESS_BAR: &str = "OmniboxViewViews";
/// Até esta altura (em pixels do programa) o campo é baixo, de poucas linhas.
const LOW_FIELD: i32 = 160;
/// Pedaços medidos para saber até onde vai o texto de um campo baixo.
const MAX_MEASURED: usize = 20;

/// O que acorda quem usa o leitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    /// Um elemento recebeu o foco.
    Focus(Node),
    /// O texto ou o cursor mudou num elemento (o caminho dele).
    Text(String),
    /// A conexão com a acessibilidade caiu.
    Closed,
    /// Pedido de fora: outra janela ativa, pausa, configuração nova.
    Wake,
}

/// Campo que passou por todas as conferências.
struct Approved {
    node: Node,
    key: FieldKey,
    owner: Owner,
    /// Janela do campo na acessibilidade, para acertar as posições.
    frame: Option<Node>,
    /// Janela do campo no Hyprland.
    window: Option<Window>,
    segments: Vec<Segment<Node>>,
    /// Elementos de onde o texto veio, para reconhecer os avisos dele.
    paths: HashSet<String>,
    address_bar: bool,
}

#[derive(Default)]
struct Search {
    window: String,
    last: Option<Instant>,
    count: u32,
}

/// Leitor do campo em foco. Crie e use numa thread só.
pub struct Reader {
    bus: Atspi,
    hypr: Option<Hyprland>,
    /// Último elemento com foco, no total e em cada programa.
    focus: Option<Node>,
    by_app: HashMap<String, Node>,
    owners: HashMap<String, Owner>,
    search: Search,
    current: Option<Approved>,
}

impl Reader {
    /// Liga a acessibilidade e começa a mandar os avisos para `signals`.
    pub fn new(signals: Sender<Signal>) -> Result<Reader, String> {
        let bus = Atspi::connect(signals)
            .map_err(|e| format!("Não consegui ligar a acessibilidade do sistema (AT-SPI): {e}"))?;
        Ok(Reader {
            bus,
            hypr: Hyprland::current(),
            focus: None,
            by_app: HashMap::new(),
            owners: HashMap::new(),
            search: Search::default(),
            current: None,
        })
    }

    /// Para de receber os avisos de texto (na pausa).
    pub fn rest(&mut self) {
        self.bus.watch(None);
        self.current = None;
    }

    /// Guarda o novo foco.
    pub fn focused(&mut self, node: Node) {
        self.search.count = 0;
        self.by_app.insert(node.owner.clone(), node.clone());
        self.focus = Some(node);
    }

    /// O aviso de texto veio de um pedaço já lido do campo atual. Os outros
    /// podem ser um parágrafo novo ou outra parte do programa (uma mensagem
    /// chegando na conversa).
    pub fn is_field_path(&self, path: &str) -> bool {
        self.current
            .as_ref()
            .is_some_and(|a| a.node.path.as_str() == path || a.paths.contains(path))
    }

    /// Lê o campo em foco seguindo a política. Bloqueante: chame fora da
    /// thread da interface.
    pub fn read(&mut self, policy: &Policy) -> Result<Focus, String> {
        let window = match &self.hypr {
            Some(h) => match h.active_window()? {
                Some(w) => Some(w),
                None => return Ok(self.leave(Focus::Nothing)),
            },
            None => None,
        };
        // Pela janela dá para recusar o programa sem nem falar com ele.
        if let Some(w) = &window
            && let Ok(pid) = u32::try_from(w.pid)
            && let Err(skip) = allowed(&Owner::new(pid, "", Some(w)), policy)
        {
            return Ok(self.leave(skip));
        }
        let Some(node) = self.find_focus(window.as_ref(), policy) else {
            return Ok(self.leave(Focus::Nothing));
        };
        match self.approve(node, window, policy) {
            Err(skip) => Ok(self.leave(skip)),
            Ok((approved, text)) => {
                self.bus.watch(Some(&approved.node.owner));
                let field = Field {
                    app: info(&approved.owner),
                    key: approved.key,
                    control: control_name(self.bus.role(&approved.node).unwrap_or(0)),
                    is_address: approved.address_bar && looks_like_address(&text),
                    text,
                };
                self.current = Some(approved);
                Ok(Focus::Field(field))
            }
        }
    }

    fn leave(&mut self, focus: Focus) -> Focus {
        self.bus.watch(None);
        focus
    }

    fn owner(&mut self, bus_name: &str, window: Option<&Window>) -> Option<Owner> {
        if let Some(o) = self.owners.get(bus_name) {
            return Some(o.clone());
        }
        let pid = self.bus.pid(bus_name)?;
        let owner = Owner::new(pid, &self.bus.app_name(bus_name), window);
        self.owners.insert(bus_name.to_string(), owner.clone());
        Some(owner)
    }

    /// O elemento é da janela ativa.
    fn belongs(&mut self, node: &Node, window: Option<&Window>) -> bool {
        let Some(window) = window else { return true };
        let Some(pid) = self.bus.pid(&node.owner) else {
            return false;
        };
        same_app(pid, window)
    }

    fn find_focus(&mut self, window: Option<&Window>, policy: &Policy) -> Option<Node> {
        let mut candidates: Vec<Node> = self.focus.iter().cloned().collect();
        candidates.extend(self.by_app.values().cloned());
        for node in candidates {
            if self.belongs(&node, window) && self.bus.states(&node).has(state::FOCUSED) {
                return Some(node);
            }
        }
        // O programa já estava com o foco antes de o leitor abrir, ou não
        // avisou.
        let address = window.map(|w| w.address.clone()).unwrap_or_default();
        if self.search.window != address {
            self.search = Search {
                window: address,
                ..Search::default()
            };
        }
        let wait = self
            .search
            .last
            .is_some_and(|t| t.elapsed() < SEARCH_INTERVAL);
        if wait || self.search.count >= MAX_SEARCHES {
            return None;
        }
        let found = self.search_focus(window, policy);
        self.search.last = Some(Instant::now());
        self.search.count += 1;
        if let Some(node) = &found {
            self.focused(node.clone());
        }
        found
    }

    fn search_focus(&mut self, window: Option<&Window>, policy: &Policy) -> Option<Node> {
        for app in self.bus.apps() {
            if !self.belongs(&app, window) {
                continue;
            }
            let owner = self.owner(&app.owner, window)?;
            if allowed(&owner, policy).is_err() {
                continue;
            }
            let mut queue: VecDeque<Node> = self
                .bus
                .children(&app)
                .into_iter()
                .filter(|w| window.is_some() || self.bus.states(w).has(state::ACTIVE))
                .collect();
            let mut seen = HashSet::new();
            while let Some(node) = queue.pop_front() {
                if seen.len() >= MAX_NODES {
                    break;
                }
                if !seen.insert(node.clone()) {
                    continue;
                }
                let states = self.bus.states(&node);
                if states.has(state::FOCUSED) && states.has(state::EDITABLE) {
                    return Some(node);
                }
                if states.has(state::SHOWING) {
                    queue.extend(self.bus.children(&node));
                }
            }
        }
        None
    }

    /// Confere o campo e lê o texto. As recusas vêm todas antes de pedir o
    /// texto.
    fn approve(
        &mut self,
        node: Node,
        window: Option<Window>,
        policy: &Policy,
    ) -> Result<(Approved, String), Focus> {
        let Some(owner) = self.owner(&node.owner, window.as_ref()) else {
            return Err(Focus::Nothing);
        };
        allowed(&owner, policy)?;
        let skip = |reason| {
            Err(Focus::Skipped {
                app: Some(info(&owner)),
                reason,
            })
        };
        let role = match self.bus.role(&node) {
            None => return Err(Focus::Nothing),
            Some(role::PASSWORD) => return skip(Skip::Password),
            Some(role::TERMINAL) => return skip(Skip::Terminal),
            Some(role) => role,
        };
        if !self.bus.states(&node).has(state::EDITABLE) {
            return skip(match role {
                role::DOCUMENT_WEB | role::DOCUMENT_FRAME | role::DOCUMENT_TEXT => Skip::ReadOnly,
                _ => Skip::NotEditable,
            });
        }
        let attributes = self.bus.attributes(&node);
        let attribute = |name: &str| attributes.get(name).map(String::as_str).unwrap_or("");
        if attribute("text-input-type") == "password" {
            return skip(Skip::Password);
        }
        let address_bar = attribute("class").ends_with(ADDRESS_BAR);
        let (name, description) = (self.bus.name(&node), self.bus.description(&node));
        if is_sensitive_name(&[
            &name,
            &description,
            attribute("id"),
            attribute("name"),
            attribute("placeholder-text"),
        ]) {
            return skip(Skip::Sensitive);
        }
        // O terminal embutido do VS Code é um campo de texto com esse nome.
        if name.trim_start().to_lowercase().starts_with("terminal") {
            return skip(Skip::Terminal);
        }

        // A janela e a página não mudam enquanto o campo é o mesmo.
        let known = self
            .current
            .as_ref()
            .filter(|a| a.node == node)
            .map(|a| a.frame.clone());
        let frame = match known {
            Some(frame) => frame,
            None => match self.surroundings(&node) {
                Ok(frame) => frame,
                Err(reason) => return skip(reason),
            },
        };

        let mut assembly = Assembly::default();
        match self.bus.length(&node) {
            Some(n) if n > policy.max_chars => return skip(Skip::TooLong),
            _ => {}
        }
        let read = self.gather(&node, &mut assembly, &mut 0, policy.max_chars);
        if assembly.chars() > policy.max_chars {
            return skip(Skip::TooLong);
        }
        if !read {
            return skip(Skip::NoText);
        }
        let (text, segments) = assembly.into_parts();
        Ok((
            Approved {
                key: FieldKey {
                    pid: owner.pid,
                    object: text_hash(&format!("{} {}", node.owner, node.path.as_str())),
                },
                paths: segments
                    .iter()
                    .map(|s| s.node.path.as_str().to_string())
                    .collect(),
                node,
                owner,
                frame,
                window,
                segments,
                address_bar,
            },
            text,
        ))
    }

    /// Sobe do campo até a janela dele. Recusa as páginas dos gerenciadores de
    /// senhas dentro do navegador.
    fn surroundings(&self, node: &Node) -> Result<Option<Node>, Skip> {
        let mut current = node.clone();
        for _ in 0..MAX_DEPTH {
            match self.bus.role(&current) {
                None => return Ok(None),
                Some(role::DOCUMENT_WEB | role::DOCUMENT_FRAME) => {
                    let title = self.bus.name(&current).to_lowercase();
                    let manager = title
                        .split(|c: char| !c.is_alphanumeric())
                        .any(|word| DEFAULT_EXCLUDED_APPS.contains(&word));
                    if manager {
                        return Err(Skip::ExcludedApp);
                    }
                }
                Some(role::DIALOG | role::FRAME | role::WINDOW) => return Ok(Some(current)),
                Some(_) => {}
            }
            let Some(parent) = self.bus.parent(&current) else {
                return Ok(None);
            };
            current = parent;
        }
        Ok(None)
    }

    /// Junta o texto do elemento e dos filhos, na ordem de leitura (editores
    /// como o Obsidian põem cada parágrafo e cada link num elemento). Devolve
    /// `false` se não havia texto nenhum.
    fn gather(
        &self,
        node: &Node,
        out: &mut Assembly<Node>,
        visited: &mut usize,
        max_chars: usize,
    ) -> bool {
        *visited += 1;
        if *visited > MAX_NODES || out.chars() > max_chars {
            return true;
        }
        let Some(text) = self.bus.text(node) else {
            let mut found = false;
            for child in self.bus.children(node) {
                found |= self.gather_child(&child, out, visited, max_chars);
            }
            return found;
        };
        let markers = text.chars().filter(|c| *c == OBJECT).count();
        let mut children = if markers > 0 {
            self.bus.embedded(node, markers).into_iter()
        } else {
            Vec::new().into_iter()
        };
        for (position, c) in text.chars().enumerate() {
            if c != OBJECT {
                out.push(node, position, c);
                continue;
            }
            let Some(child) = children.next() else {
                out.push_unplaced("\u{fffc}");
                continue;
            };
            let before = out.chars();
            let is_text = self.gather_child(&child, out, visited, max_chars);
            if !is_text && out.chars() == before {
                // Uma imagem no meio do texto: se o nome dela for o próprio
                // emoji, vale ele.
                let name = self.bus.name(&child);
                let emoji = !name.is_empty()
                    && name.chars().count() <= 8
                    && !name
                        .chars()
                        .any(|c| c.is_alphanumeric() || c.is_whitespace());
                out.push_unplaced(if emoji { &name } else { "\u{fffc}" });
            }
        }
        true
    }

    fn gather_child(
        &self,
        node: &Node,
        out: &mut Assembly<Node>,
        visited: &mut usize,
        max_chars: usize,
    ) -> bool {
        let Some(role) = self.bus.role(node) else {
            return false;
        };
        if role == role::PASSWORD {
            return false;
        }
        let block = matches!(
            role,
            role::PARAGRAPH
                | role::HEADING
                | role::SECTION
                | role::LIST_ITEM
                | role::BLOCK_QUOTE
                | role::TABLE_CELL
        );
        if block {
            out.block_edge();
        }
        let found = self.gather(node, out, visited, max_chars);
        if block {
            out.block_edge();
        }
        found
    }

    /// Hash do texto que o campo da última leitura tem agora, mesmo sem foco.
    /// `None` se ele sumiu.
    pub fn current_hash(&mut self) -> Option<u64> {
        let approved = self.current.as_ref()?;
        self.bus.role(&approved.node)?;
        if !self.bus.states(&approved.node).has(state::SHOWING) {
            return None;
        }
        let mut assembly = Assembly::default();
        self.gather(&approved.node, &mut assembly, &mut 0, crate::MAX_CHARS);
        let (text, segments) = assembly.into_parts();
        let hash = text_hash(&text);
        if let Some(a) = &mut self.current {
            a.segments = segments;
        }
        Some(hash)
    }

    /// Onde estão os trechos `spans` (início e tamanho em UTF-16) do texto da
    /// última leitura, contados do canto da janela que o Hyprland desenha, em
    /// pixels lógicos. Trechos fora da vista ficam sem retângulos. `None` se o
    /// programa não informa nem onde está o campo.
    pub fn locate(&self, key: FieldKey, text: &str, spans: &[(usize, usize)]) -> Option<Located> {
        let approved = self.current.as_ref().filter(|a| a.key == key)?;
        let window = match (&self.hypr, &approved.window) {
            (Some(h), Some(w)) => h
                .windows()
                .ok()?
                .into_iter()
                .find(|now| now.address == w.address),
            _ => None,
        };
        let mut fallback: Option<Located> = None;
        for origin in [Origin::Screen, Origin::Window] {
            let Some(field) = self.bus.extents(&approved.node, origin) else {
                continue;
            };
            let mut answered = false;
            let rects: Vec<Vec<Rect>> = spans
                .iter()
                .map(|&(offset, length)| {
                    let (start, end) = text::chars_of_utf16(text, offset, length);
                    let mut lines: Vec<Rect> = Vec::new();
                    for (i, from, to) in text::words_in(text, &approved.segments, start, end) {
                        let node = &approved.segments[i].node;
                        let Some(r) = self.bus.range_extents(node, from, to, origin) else {
                            continue;
                        };
                        if r.is_empty() {
                            continue;
                        }
                        answered = true;
                        match lines.last_mut() {
                            Some(line) if line.same_line(&r) => *line = line.union(&r),
                            _ => lines.push(r),
                        }
                    }
                    lines.retain(|r| r.visible_in(&field));
                    lines
                })
                .collect();
            let placed = rects.iter().any(|r| !r.is_empty());
            let frame = approved
                .frame
                .as_ref()
                .and_then(|f| self.bus.extents(f, origin));
            let fix = |r: Rect| match (&frame, &window) {
                (Some(frame), Some(w)) => r.in_window(frame, w.size[0], w.size[1]),
                (Some(frame), None) => r.in_window(frame, 0, 0),
                _ => r,
            };
            let text_bounds = (field.height <= LOW_FIELD)
                .then(|| self.text_bounds(&approved.segments, origin))
                .flatten();
            let located = Located {
                window: window.as_ref().map(|w| w.address.clone()),
                window_at: window.as_ref().map(|w| (w.at[0], w.at[1])),
                window_size: window.as_ref().map(|w| (w.size[0], w.size[1])),
                positions: answered,
                field: fix(field),
                rects: rects
                    .into_iter()
                    .map(|lines| lines.into_iter().map(fix).collect())
                    .collect(),
                text: text_bounds.map(fix),
                address_bar: approved.address_bar,
            };
            // Vale a primeira origem em que algum trecho cai dentro do campo.
            if placed {
                return Some(located);
            }
            if fallback.as_ref().is_none_or(|f| answered && !f.positions) {
                fallback = Some(located);
            }
        }
        fallback
    }

    /// Retângulo em volta do texto todo.
    fn text_bounds(&self, segments: &[Segment<Node>], origin: Origin) -> Option<Rect> {
        if segments.len() > MAX_MEASURED {
            return None;
        }
        segments
            .iter()
            .filter_map(|s| {
                let end = s.node_start + s.len;
                self.bus
                    .range_extents(&s.node, s.node_start, end, origin)
                    .filter(|r| !r.is_empty())
            })
            .reduce(|a, b| a.union(&b))
    }
}

fn info(owner: &Owner) -> AppInfo {
    AppInfo {
        process: owner.process.clone(),
        pid: owner.pid,
    }
}

/// O programa pode ser lido.
fn allowed(owner: &Owner, policy: &Policy) -> Result<(), Focus> {
    let reason = if owner.pid == policy.own_pid {
        Skip::OwnApp
    } else if is_excluded_owner(&owner.names, &policy.excluded_apps) {
        Skip::ExcludedApp
    } else if is_terminal(&owner.names) {
        Skip::Terminal
    } else {
        return Ok(());
    };
    Err(Focus::Skipped {
        app: Some(info(owner)),
        reason,
    })
}

/// O processo é o da janela, ou um dos que ele abriu (ou que o abriu).
fn same_app(pid: u32, window: &Window) -> bool {
    let Ok(window_pid) = u32::try_from(window.pid) else {
        return false;
    };
    if is_ancestor(window_pid, pid) || is_ancestor(pid, window_pid) {
        return true;
    }
    // Um app em Flatpak fala pelo proxy da caixa de areia dele.
    let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
    comm.trim() == "xdg-dbus-proxy"
}

/// Nome do tipo de campo, para o painel.
fn control_name(role: u32) -> &'static str {
    match role {
        role::ENTRY | role::COMBO_BOX => "campo",
        role::TEXT | role::PARAGRAPH | role::SECTION => "texto",
        role::DOCUMENT_WEB | role::DOCUMENT_FRAME | role::DOCUMENT_TEXT => "documento",
        _ => "editor",
    }
}
