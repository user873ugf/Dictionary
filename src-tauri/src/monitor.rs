//! Corretor no PC inteiro: uma thread que, com a opção ligada, acompanha o
//! campo de texto em foco (`focus_text`) e, quando o texto para de mudar,
//! verifica-o com o corretor (idioma por frase, modo estrito: frases curtas sem
//! contexto não são marcadas). Os erros aparecem marcados na própria janela do
//! programa ([`crate::marks`], [`crate::plugin`]), e um clique neles abre o
//! balão com a explicação ([`crate::balloon`]).
//!
//! Segurança:
//! - o texto lido fica só na memória desta thread, enquanto as marcas dele estão
//!   na tela. Nada vai para o disco; o histórico recebe só o erro em si;
//! - não há registro de teclas: o texto vem da acessibilidade, e só é
//!   verificado depois que fica parado;
//! - senhas, campos de cartão/código, terminais, apps excluídos e o próprio app
//!   nunca são lidos (veja `focus_text`);
//! - o plugin recebe só retângulos e cores;
//! - "Pausar corretor global" na bandeja para tudo na hora.
//!
//! O resultado vai também para o painel da aba Corrigir, por eventos:
//! [`STATUS_EVENT`] com o estado e [`RESULT_EVENT`] com os erros de cada
//! verificação, sem a frase.

use std::cell::OnceCell;
use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use focus_text::{Field, FieldKey, Focus, Located, Policy, Reader, Rect, Signal, Skip, Watcher};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::plugin::{PluginEvent, PluginStatus};
use crate::settings::MonitorSettings;
use crate::{SettingsState, address_bar, balloon, marks, plugin};

pub const STATUS_EVENT: &str = "monitor-status";
pub const RESULT_EVENT: &str = "monitor-result";

/// Volta de segurança, para os programas que não avisam tudo o que muda. O
/// normal é acordar com os avisos.
const TICK: Duration = Duration::from_secs(2);
/// O mesmo, com marcas na tela: confere se o texto continua debaixo delas.
const MARKED_TICK: Duration = Duration::from_secs(1);
/// Espera para tentar de novo depois de uma falha na acessibilidade.
const RETRY: Duration = Duration::from_secs(5);
/// Com marcas na tela, elas acompanham a digitação com este atraso.
const FOLLOW: Duration = Duration::from_millis(60);
/// Depois de rolar, as marcas voltam quando duas medidas seguidas, com este
/// intervalo, dão no mesmo lugar.
const SETTLE: Duration = Duration::from_millis(120);
/// Maior número de erros marcados num campo.
const MAX_MARKS: usize = 40;
/// Leituras seguidas sem achar o campo antes de tirar as marcas.
const MAX_MISSES: u8 = 3;

/// O que o corretor global está fazendo.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Watch {
    /// Desligado nas Configurações.
    Off,
    Paused,
    /// A acessibilidade do sistema não respondeu.
    Unsupported {
        message: String,
    },
    /// Nada em foco.
    Idle,
    /// Foco num lugar que não é lido.
    Skipped {
        app: Option<String>,
        reason: Skip,
        message: String,
    },
    /// Foco num campo de texto; espera o usuário parar de digitar.
    Watching {
        app: String,
        control: String,
        /// Erros na última verificação deste texto.
        errors: usize,
        /// Erros marcados na tela agora.
        marked: usize,
        /// O programa informa a posição das palavras (sem isso, só há o selo).
        positions: bool,
    },
    Checking {
        app: String,
    },
    /// A verificação falhou (corretor não instalado, não abriu…).
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct MonitorStatus {
    #[serde(flatten)]
    pub watch: Watch,
    pub enabled: bool,
    pub paused: bool,
    /// O plugin que desenha as marcas.
    pub marks: PluginStatus,
}

/// Resultado de uma verificação, para o modo de teste. Sem o texto e sem a
/// frase de cada erro: só a palavra marcada, a regra e as sugestões.
#[derive(Debug, Clone, Serialize)]
pub struct MonitorResult {
    pub app: String,
    pub control: String,
    /// Hora da verificação (ms desde 1970).
    pub at_ms: u64,
    pub elapsed_ms: u64,
    /// Tamanho do texto verificado, em caracteres.
    pub chars: usize,
    /// Idioma de cada frase ("pt-BR", ou nulo se não foi verificada).
    pub languages: Vec<Option<String>>,
    pub issues: Vec<grammar_core::Issue>,
}

#[derive(Debug, Clone)]
struct Current {
    watch: Watch,
    enabled: bool,
}

pub struct MonitorState {
    paused: AtomicBool,
    /// Pedido de nova verificação (dicionário pessoal ou regra mudou).
    recheck: AtomicBool,
    current: Mutex<Current>,
    /// Cliques e rolagens avisados pelo plugin, ainda não tratados.
    events: Mutex<Vec<PluginEvent>>,
    signals: Sender<Signal>,
    receiver: Mutex<Option<Receiver<Signal>>>,
}

impl Default for MonitorState {
    fn default() -> Self {
        let (signals, receiver) = channel();
        MonitorState {
            paused: AtomicBool::new(false),
            recheck: AtomicBool::new(false),
            current: Mutex::new(Current {
                watch: Watch::Off,
                enabled: false,
            }),
            events: Mutex::default(),
            signals,
            receiver: Mutex::new(Some(receiver)),
        }
    }
}

impl MonitorState {
    fn paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }
}

fn monitor_settings(app: &AppHandle) -> MonitorSettings {
    app.state::<SettingsState>()
        .current
        .lock()
        .unwrap()
        .monitor
        .clone()
}

/// Muda o estado e avisa as janelas (só quando muda de fato).
fn set_watch(app: &AppHandle, watch: Watch, enabled: bool) {
    {
        let state = app.state::<MonitorState>();
        let mut current = state.current.lock().unwrap();
        if current.watch == watch && current.enabled == enabled {
            return;
        }
        *current = Current { watch, enabled };
    }
    emit_status(app);
}

pub fn emit_status(app: &AppHandle) {
    let _ = app.emit(STATUS_EVENT, status(app));
}

/// Acorda a thread do corretor: algo mudou fora dela.
pub fn wake(app: &AppHandle) {
    let _ = app.state::<MonitorState>().signals.send(Signal::Wake);
}

pub fn plugin_event(app: &AppHandle, event: PluginEvent) {
    app.state::<MonitorState>()
        .events
        .lock()
        .unwrap()
        .push(event);
    wake(app);
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Abre a thread do corretor global (fica parada enquanto a opção estiver
/// desligada).
pub fn start(app: &AppHandle) {
    let Some(signals) = app.state::<MonitorState>().receiver.lock().unwrap().take() else {
        return;
    };
    let app = app.clone();
    std::thread::Builder::new()
        .name("corretor-global".into())
        .spawn(move || Monitor::new(app, signals).run())
        .ok();
}

/// Erros do campo que estão na tela.
struct Shown {
    key: FieldKey,
    hash: u64,
    /// Texto verificado, para as marcas acompanharem a digitação. Só na
    /// memória; some junto com as marcas.
    text: String,
    issues: Vec<grammar_core::Issue>,
    /// Última medida e o desenho que está na tela.
    located: Option<Located>,
    drawing: Option<marks::Drawing>,
    /// As marcas estão escondidas, à espera de o texto parar (rolagem): quando
    /// medir de novo.
    settle: Option<Instant>,
    /// Leituras seguidas, com o foco fora, sem achar o campo.
    misses: u8,
}

impl Shown {
    fn window(&self) -> Option<&str> {
        self.located.as_ref()?.window.as_deref()
    }
}

/// A thread do corretor.
struct Monitor {
    app: AppHandle,
    signals: Receiver<Signal>,
    reader: Option<Reader>,
    watcher: Watcher,
    settings: Option<MonitorSettings>,
    shown: Option<Shown>,
    recorded: Recorded,
    /// Fonte da interface do sistema, pedida na primeira vez que faz falta.
    ui_font: OnceCell<String>,
    /// Quando ler o texto para as marcas acompanharem a digitação.
    follow: Option<Instant>,
    /// Quando ler mesmo sem aviso nenhum.
    tick: Instant,
}

impl Monitor {
    fn new(app: AppHandle, signals: Receiver<Signal>) -> Monitor {
        Monitor {
            app,
            signals,
            reader: None,
            watcher: Watcher::new(Duration::from_millis(crate::settings::REALTIME_IDLE_MS)),
            settings: None,
            shown: None,
            recorded: Recorded::default(),
            ui_font: OnceCell::new(),
            follow: None,
            tick: Instant::now(),
        }
    }

    fn run(mut self) {
        let mut wait = Duration::ZERO;
        loop {
            let Some(read_now) = self.listen(wait) else {
                return;
            };
            wait = self.step(read_now);
        }
    }

    /// Espera um aviso ou o fim de `wait`, e guarda o que os avisos dizem.
    /// Devolve se é preciso ler já; `None` quando o app fecha.
    fn listen(&mut self, wait: Duration) -> Option<bool> {
        use std::sync::mpsc::RecvTimeoutError;
        let first = match self.signals.recv_timeout(wait) {
            Ok(signal) => signal,
            Err(RecvTimeoutError::Timeout) => return Some(false),
            Err(RecvTimeoutError::Disconnected) => return None,
        };
        let mut read_now = false;
        let more: Vec<Signal> = self.signals.try_iter().collect();
        for signal in std::iter::once(first).chain(more) {
            match signal {
                Signal::Wake => read_now = true,
                Signal::Closed => {
                    self.reader = None;
                    read_now = true;
                }
                Signal::Focus(node) => {
                    if let Some(reader) = &mut self.reader {
                        reader.focused(node);
                    }
                    read_now = true;
                }
                Signal::Text(path) => {
                    let now = Instant::now();
                    if self.reader.as_ref().is_some_and(|r| r.is_field_path(&path)) {
                        self.watcher.touch(now);
                    } else {
                        self.watcher.nudge(now);
                    }
                    if self.shown.is_some() {
                        self.follow.get_or_insert(now + FOLLOW);
                    }
                }
            }
        }
        Some(read_now)
    }

    /// Uma volta: lê, verifica e desenha o que for preciso. Devolve quanto
    /// esperar pela próxima.
    fn step(&mut self, read_now: bool) -> Duration {
        let app = self.app.clone();
        let state = app.state::<MonitorState>();
        let events = std::mem::take(&mut *state.events.lock().unwrap());
        let settings = monitor_settings(&app);
        if state.recheck.swap(false, Ordering::Relaxed) || self.settings.as_ref() != Some(&settings)
        {
            self.watcher.reset();
            self.watcher.idle = Duration::from_millis(settings.idle_ms.clamp(300, 10_000));
            self.settings = Some(settings.clone());
            self.clear();
        }
        if !settings.enabled {
            // Solta a conexão com a acessibilidade enquanto estiver desligado.
            self.reader = None;
            self.clear();
            set_watch(&app, Watch::Off, false);
            return Duration::MAX;
        }
        if state.paused() {
            self.stop_reading();
            set_watch(&app, Watch::Paused, true);
            return Duration::MAX;
        }
        plugin::ensure(&app);
        if self.reader.is_none() {
            match Reader::new(state.signals.clone()) {
                Ok(reader) => self.reader = Some(reader),
                Err(message) => {
                    self.clear();
                    set_watch(&app, Watch::Unsupported { message }, true);
                    return RETRY;
                }
            }
        }

        for event in events {
            self.plugin_event(event);
        }
        let now = Instant::now();
        let reached = |at: Option<Instant>| at.is_some_and(|at| now >= at);
        if reached(self.shown.as_ref().and_then(|s| s.settle)) {
            self.settle();
        }
        if read_now || now >= self.tick || reached(self.follow) || reached(self.watcher.due_at()) {
            self.follow = None;
            self.read(&settings);
            let tick = if self.shown.is_some() {
                MARKED_TICK
            } else {
                TICK
            };
            self.tick = Instant::now() + tick;
        }
        // Pausado no meio da verificação: não deixa nada na tela.
        if state.paused() {
            self.stop_reading();
            return Duration::ZERO;
        }

        let next = [
            self.follow,
            self.watcher.due_at(),
            self.shown.as_ref().and_then(|s| s.settle),
        ];
        next.into_iter()
            .flatten()
            .map(|at| at.saturating_duration_since(Instant::now()))
            .fold(
                self.tick.saturating_duration_since(Instant::now()),
                Duration::min,
            )
    }

    fn stop_reading(&mut self) {
        self.watcher.forget();
        self.follow = None;
        if let Some(reader) = &mut self.reader {
            reader.rest();
        }
        self.clear();
    }

    /// Tira as marcas e o balão da tela, e o texto da memória.
    fn clear(&mut self) {
        self.follow = None;
        if self.shown.take().is_some() {
            erase(&self.app);
        }
    }

    fn read(&mut self, settings: &MonitorSettings) {
        let policy = Policy {
            excluded_apps: settings.excluded_apps.clone(),
            own_pid: std::process::id(),
            max_chars: focus_text::MAX_CHARS,
        };
        let Some(reader) = &mut self.reader else {
            return;
        };
        match reader.read(&policy) {
            Ok(Focus::Field(field)) => self.field(field, settings),
            Ok(Focus::Nothing) => {
                self.unfocused();
                set_watch(&self.app, Watch::Idle, true);
            }
            Ok(Focus::Skipped { app, reason }) => {
                self.unfocused();
                let watch = Watch::Skipped {
                    app: app.map(|a| a.process),
                    reason,
                    message: reason.describe().into(),
                };
                set_watch(&self.app, watch, true);
            }
            Err(message) => {
                self.unfocused();
                set_watch(&self.app, Watch::Error { message }, true);
            }
        }
    }

    /// O foco saiu do campo (um clique fora dele, outro programa): as marcas
    /// ficam enquanto o campo continua na tela com o mesmo texto.
    fn unfocused(&mut self) {
        self.watcher.forget();
        let (Some(shown), Some(reader)) = (&mut self.shown, &mut self.reader) else {
            return;
        };
        match reader.current_hash() {
            Some(hash) if hash == shown.hash => {
                shown.misses = 0;
                self.refresh();
            }
            // O programa limpou o campo.
            Some(_) => self.clear(),
            None => {
                shown.misses += 1;
                if shown.misses >= MAX_MISSES {
                    self.clear();
                }
            }
        }
    }

    fn field(&mut self, field: Field, settings: &MonitorSettings) {
        let hash = focus_text::text_hash(&field.text);
        if field.is_address || self.shown.as_ref().is_some_and(|s| s.key != field.key) {
            self.clear();
        }
        if let Some(shown) = &mut self.shown
            && shown.hash != hash
        {
            // O usuário está escrevendo: as marcas acompanham o texto até a
            // próxima verificação, sem a palavra que está sendo editada.
            let issues = std::mem::take(&mut shown.issues);
            shown.issues = shift_issues(&shown.text, &field.text, issues);
            shown.issues.retain(|i| !still_typing(&field.text, i));
            shown.text = field.text.clone();
            shown.hash = hash;
            balloon::hide(&self.app);
            if shown.issues.is_empty() {
                self.clear();
            }
        }
        let due = self.watcher.observe(field.key, hash, Instant::now());
        if due && !field.is_address && !field.text.trim().is_empty() {
            let checking = Watch::Checking {
                app: field.app.process.clone(),
            };
            set_watch(&self.app, checking, true);
            if let Err(message) = self.check(&field, hash, settings) {
                set_watch(&self.app, Watch::Error { message }, true);
                return;
            }
        }
        self.refresh();
        let shown = self.shown.as_ref();
        let watch = Watch::Watching {
            app: field.app.process,
            control: field.control.to_string(),
            errors: shown.map_or(0, |s| s.issues.len()),
            marked: shown
                .and_then(|s| s.drawing.as_ref())
                .map_or(0, |d| d.marked),
            positions: shown
                .and_then(|s| s.located.as_ref())
                .is_none_or(|l| l.positions),
        };
        set_watch(&self.app, watch, true);
    }

    /// Verifica o texto do campo, grava os erros novos no histórico e avisa o
    /// painel.
    fn check(
        &mut self,
        field: &Field,
        hash: u64,
        settings: &MonitorSettings,
    ) -> Result<(), String> {
        let app = &self.app;
        let response = crate::grammar::check_blocking(app, field.text.clone(), None, false)?;
        if app.state::<MonitorState>().paused() {
            return Ok(());
        }
        let mut result = response.result;
        for issue in &mut result.issues {
            issue.sentence.clear();
        }
        record_errors(
            app,
            &field.text,
            field.key,
            &result.issues,
            &mut self.recorded,
        );
        let _ = app.emit(
            RESULT_EVENT,
            MonitorResult {
                app: field.app.process.clone(),
                control: field.control.to_string(),
                at_ms: now_ms(),
                elapsed_ms: response.elapsed_ms,
                chars: field.text.chars().count(),
                languages: result.spans.iter().map(|s| s.language.clone()).collect(),
                issues: result.issues.clone(),
            },
        );
        // Tipos desmarcados em Configurações não aparecem na tela, nem a palavra
        // que ainda está sendo digitada.
        let issues: Vec<_> = result
            .issues
            .into_iter()
            .filter(|i| settings.underline.get(i.category).visible)
            .filter(|i| !still_typing(&field.text, i))
            .take(MAX_MARKS)
            .collect();
        if issues.is_empty() {
            self.clear();
            return Ok(());
        }
        // Mesmo campo: o desenho antigo fica até o novo, para não piscar.
        let old = self.shown.take();
        let (located, drawing, settle) = match old {
            Some(old) => (old.located, old.drawing, old.settle),
            None => (None, None, None),
        };
        self.shown = Some(Shown {
            key: field.key,
            hash,
            text: field.text.clone(),
            issues,
            located,
            drawing,
            settle,
            misses: 0,
        });
        Ok(())
    }

    fn locate(&self) -> Option<Located> {
        let (reader, shown) = (self.reader.as_ref()?, self.shown.as_ref()?);
        let spans: Vec<_> = shown.issues.iter().map(|i| (i.offset, i.length)).collect();
        let located = reader.locate(shown.key, &shown.text, &spans)?;
        let font = || {
            let font = self.ui_font.get_or_init(|| address_bar::ui_font(&self.app));
            font.clone()
        };
        Some(address_bar::place(located, &shown.text, &spans, font))
    }

    /// Mede de novo e redesenha, se algo mudou de lugar.
    fn refresh(&mut self) {
        if self.shown.as_ref().is_none_or(|s| s.settle.is_some()) {
            return;
        }
        let located = self.locate();
        self.draw(located);
    }

    /// Espera o texto parar depois de uma rolagem.
    fn settle(&mut self) {
        let located = self.locate();
        let Some(shown) = &mut self.shown else {
            return;
        };
        if located.is_some() && located != shown.located {
            shown.located = located;
            shown.settle = Some(Instant::now() + SETTLE);
            return;
        }
        shown.settle = None;
        self.draw(located);
    }

    fn draw(&mut self, located: Option<Located>) {
        // Uma resposta perdida não apaga as marcas.
        let (Some(shown), Some(located)) = (&mut self.shown, located) else {
            return;
        };
        if plugin::status(&self.app) == PluginStatus::Ready {
            let settings = monitor_settings(&self.app);
            let (styles, badge) = (settings.underline.clamped(), settings.badge.clamped());
            let drawing = marks::draw(&located, &shown.issues, &styles, &badge);
            if let Some(drawing) = drawing
                && shown.drawing.as_ref() != Some(&drawing)
            {
                match plugin::send(&self.app, &drawing.command) {
                    Ok(()) => shown.drawing = Some(drawing),
                    Err(e) => eprintln!("corretor global: marcas: {e}"),
                }
            }
        }
        shown.located = Some(located);
    }

    fn plugin_event(&mut self, event: PluginEvent) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        let window = match &event {
            PluginEvent::Mark { window, .. }
            | PluginEvent::Badge { window }
            | PluginEvent::Moved { window } => window,
        };
        if shown.window() != Some(window) {
            return;
        }
        match event {
            PluginEvent::Moved { .. } => {
                shown.drawing = None;
                shown.settle = Some(Instant::now() + SETTLE);
                balloon::hide(&self.app);
            }
            PluginEvent::Mark { index, .. } => {
                let rect = shown
                    .located
                    .as_ref()
                    .and_then(|l| l.rects.get(index)?.first().copied());
                self.open_balloon(index, rect);
            }
            PluginEvent::Badge { .. } => {
                let rect = shown.drawing.as_ref().and_then(|d| d.badge);
                self.open_balloon(0, rect);
            }
        }
    }

    /// Abre o balão no erro `index`, ao lado de `rect` (contado do canto da
    /// janela, que pode ter mudado de lugar desde a última medida).
    fn open_balloon(&self, index: usize, rect: Option<Rect>) {
        let (Some(shown), Some(rect)) = (&self.shown, rect) else {
            return;
        };
        let at = crate::desktop::hyprland(&self.app)
            .and_then(|h| h.windows().ok())
            .and_then(|windows| {
                let address = shown.window()?;
                windows.into_iter().find(|w| w.address == address)
            })
            .map(|w| w.at);
        let (Some([x, y]), true) = (at, index < shown.issues.len()) else {
            return;
        };
        let content = balloon::Content {
            issues: shown.issues.clone(),
            index,
        };
        let anchor = Rect {
            left: rect.left + x,
            top: rect.top + y,
            ..rect
        };
        balloon::show(&self.app, content, anchor);
    }
}

/// Tira as marcas e o balão da tela.
fn erase(app: &AppHandle) {
    balloon::hide(app);
    if plugin::status(app) == PluginStatus::Ready {
        let _ = plugin::send(app, "limpar");
    }
}

/// O app vai fechar: não deixa marcas para trás.
pub fn shutdown(app: &AppHandle) {
    erase(app);
}

/// Verifica de novo o campo em foco (depois de mudar o dicionário pessoal
/// ou desligar uma regra pelo balão).
#[tauri::command]
pub fn monitor_recheck(app: AppHandle) {
    let state = app.state::<MonitorState>();
    state.recheck.store(true, Ordering::Relaxed);
    balloon::hide(&app);
    wake(&app);
}

pub fn status(app: &AppHandle) -> MonitorStatus {
    let state = app.state::<MonitorState>();
    let current = state.current.lock().unwrap().clone();
    MonitorStatus {
        watch: current.watch,
        enabled: current.enabled,
        paused: state.paused(),
        marks: plugin::status(app),
    }
}

/// Pausa ou retoma (bandeja e modo de teste). A pausa vale até retomar ou
/// fechar o app.
pub fn set_paused(app: &AppHandle, paused: bool) -> MonitorStatus {
    let state = app.state::<MonitorState>();
    state.paused.store(paused, Ordering::Relaxed);
    crate::tray::set_monitor_paused(app, paused);
    {
        let mut current = state.current.lock().unwrap();
        if current.enabled {
            current.watch = if paused { Watch::Paused } else { Watch::Idle };
        }
    }
    if paused {
        // Já, sem esperar uma verificação que esteja no meio.
        erase(app);
    }
    wake(app);
    emit_status(app);
    status(app)
}

/// Erros já gravados no histórico neste campo (regra + palavra), para não
/// gravar de novo a cada verificação enquanto o usuário escreve.
#[derive(Default)]
struct Recorded {
    key: Option<FieldKey>,
    seen: HashSet<String>,
}

impl Recorded {
    /// Devolve `true` se o erro ainda não foi gravado neste campo.
    fn first_time(&mut self, key: FieldKey, issue: &grammar_core::Issue) -> bool {
        if self.key != Some(key) {
            self.key = Some(key);
            self.seen.clear();
        }
        self.seen.insert(format!(
            "{}\u{0}{}",
            issue.rule_id,
            issue.error.to_lowercase()
        ))
    }
}

/// Desloca os erros da verificação anterior para o texto novo, enquanto o
/// usuário escreve (as marcas acompanham o texto até a próxima verificação).
/// O trecho editado é achado pelo começo e pelo fim iguais; os erros antes
/// dele ficam, os depois andam junto, e os que tocam nele saem (a palavra
/// que está sendo corrigida). Posições em unidades UTF-16.
fn shift_issues(
    old: &str,
    new: &str,
    issues: Vec<grammar_core::Issue>,
) -> Vec<grammar_core::Issue> {
    let a: Vec<u16> = old.encode_utf16().collect();
    let b: Vec<u16> = new.encode_utf16().collect();
    let word = |s: &[u16], i: usize| {
        s.get(i)
            .and_then(|&u| char::from_u32(u as u32))
            .is_some_and(char::is_alphanumeric)
    };
    let mut prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    // Edição no meio de uma palavra conta a palavra inteira como editada
    // ("escrevendo erado" → "erado" não pode virar "e" + "rado").
    while prefix > 0 && word(&a, prefix - 1) && (word(&a, prefix) || word(&b, prefix)) {
        prefix -= 1;
    }
    let max_suffix = a.len().min(b.len()) - prefix;
    let mut suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(max_suffix)
        .take_while(|(x, y)| x == y)
        .count();
    while suffix > 0 && {
        let (sa, sb) = (a.len() - suffix, b.len() - suffix);
        word(&a, sa) && ((sa > 0 && word(&a, sa - 1)) || (sb > 0 && word(&b, sb - 1)))
    } {
        suffix -= 1;
    }
    // Trecho trocado: a[prefix..a.len()-suffix] virou b[prefix..b.len()-suffix].
    let old_end = a.len() - suffix;
    let delta = b.len() as isize - a.len() as isize;
    issues
        .into_iter()
        .filter_map(|mut i| {
            let end = i.offset + i.length;
            if end < prefix || (end == prefix && prefix < old_end) {
                // Antes da edição (ou colado nela, se foi apagado algo).
                Some(i)
            } else if i.offset > old_end || (i.offset == old_end && old_end > prefix) {
                i.offset = (i.offset as isize + delta) as usize;
                Some(i)
            } else if end == prefix && prefix == old_end {
                // Inserção logo depois do erro: se emendou letras na palavra,
                // ela mudou; se foi um espaço ou pontuação, o erro continua.
                let typed = &b[prefix..b.len() - suffix];
                let continues_word = char::decode_utf16(typed.iter().copied())
                    .next()
                    .and_then(|c| c.ok())
                    .is_some_and(char::is_alphanumeric);
                (!continues_word).then_some(i)
            } else {
                None
            }
        })
        .collect()
}

/// O erro termina no fim do texto, colado numa letra: é a palavra que o
/// usuário ainda está digitando ("conhe|"). Não é marcada nem vai para o
/// histórico.
fn still_typing(text: &str, issue: &grammar_core::Issue) -> bool {
    let len: usize = text.encode_utf16().count();
    issue.offset + issue.length >= len && text.chars().last().is_some_and(char::is_alphanumeric)
}

fn record_errors(
    app: &AppHandle,
    text: &str,
    key: FieldKey,
    issues: &[grammar_core::Issue],
    recorded: &mut Recorded,
) {
    for issue in issues {
        if still_typing(text, issue) || !recorded.first_time(key, issue) {
            continue;
        }
        // Só o erro: a palavra, o tipo, a regra e a correção. Sem a frase e
        // sem o app.
        let mut event = history_core::NewEvent::new(
            history_core::Kind::Correction,
            history_core::Origin::Global,
            issue.error.clone(),
        );
        event.lang = Some(issue.language.clone());
        event.category = Some(issue.category.as_str().to_string());
        event.rule = Some(issue.rule_id.clone());
        event.message = Some(if issue.rule.is_empty() {
            issue.message.clone()
        } else {
            issue.rule.clone()
        });
        event.result = issue.replacements.first().cloned();
        if let Err(e) = crate::library::record(app, event) {
            eprintln!("corretor global: histórico: {e}");
        }
    }
}

pub fn toggle_paused(app: &AppHandle) {
    let paused = app.state::<MonitorState>().paused.load(Ordering::Relaxed);
    set_paused(app, !paused);
}

#[tauri::command]
pub fn monitor_status(app: AppHandle) -> MonitorStatus {
    status(&app)
}

/// Liga ou desliga pelo painel da aba Corrigir (a mesma opção das
/// Configurações).
#[tauri::command]
pub fn monitor_set_enabled(app: AppHandle, enabled: bool) -> Result<(), String> {
    {
        let state = app.state::<SettingsState>();
        let mut current = state.current.lock().unwrap();
        current.monitor.enabled = enabled;
        current
            .save(&state.path)
            .map_err(|e| format!("Não foi possível salvar as configurações: {e}"))?;
    }
    wake(&app);
    Ok(())
}

#[tauri::command]
pub fn monitor_set_paused(app: AppHandle, paused: bool) -> MonitorStatus {
    set_paused(&app, paused)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(offset: usize, error: &str) -> grammar_core::Issue {
        grammar_core::Issue {
            offset,
            length: error.encode_utf16().count(),
            error: error.into(),
            message: String::new(),
            short_message: None,
            replacements: vec![],
            category: grammar_core::Category::Spelling,
            category_name: String::new(),
            rule_id: "R".into(),
            rule: String::new(),
            issue_type: String::new(),
            sentence: String::new(),
            urls: vec![],
            language: "pt-BR".into(),
        }
    }

    fn offsets(issues: &[grammar_core::Issue]) -> Vec<(usize, &str)> {
        issues
            .iter()
            .map(|i| (i.offset, i.error.as_str()))
            .collect()
    }

    #[test]
    fn marks_follow_the_text_while_typing() {
        let old = "eu estou escrevendo erado agora";
        let issues = vec![issue(3, "estou"), issue(20, "erado")];
        // Digitou no fim: nada muda.
        let new = "eu estou escrevendo erado agora mesmo";
        assert_eq!(
            offsets(&shift_issues(old, new, issues.clone())),
            vec![(3, "estou"), (20, "erado")]
        );
        // Inseriu antes dos dois: os dois andam.
        let new = "ah eu estou escrevendo erado agora";
        assert_eq!(
            offsets(&shift_issues(old, new, issues.clone())),
            vec![(6, "estou"), (23, "erado")]
        );
        // Editou dentro de "erado": ele sai, "estou" fica.
        let new = "eu estou escrevendo errado agora";
        assert_eq!(
            offsets(&shift_issues(old, new, issues.clone())),
            vec![(3, "estou")]
        );
        // Apagou uma palavra entre os dois: o segundo volta.
        let new = "eu estou erado agora";
        assert_eq!(
            offsets(&shift_issues(old, new, issues.clone())),
            vec![(3, "estou"), (9, "erado")]
        );
        // Emendou letras logo depois do erro: a palavra mudou.
        let old = "erado";
        assert!(shift_issues(old, "erados", vec![issue(0, "erado")]).is_empty());
        // Um espaço depois do erro: continua.
        assert_eq!(
            shift_issues(old, "erado ", vec![issue(0, "erado")]).len(),
            1
        );
    }

    #[test]
    fn word_being_typed_is_not_recorded() {
        assert!(still_typing("Eu conhe", &issue(3, "conhe")));
        assert!(!still_typing("Eu conhe ", &issue(3, "conhe")));
        assert!(!still_typing("Eu foi.", &issue(0, "Eu foi")));
        assert!(!still_typing("umm teste", &issue(0, "umm")));
    }

    #[test]
    fn each_error_is_recorded_once_per_field() {
        let a = FieldKey {
            pid: 1,
            ..Default::default()
        };
        let b = FieldKey {
            pid: 2,
            ..Default::default()
        };
        let mut r = Recorded::default();
        assert!(r.first_time(a, &issue(0, "umm")));
        assert!(!r.first_time(a, &issue(10, "Umm")));
        assert!(r.first_time(a, &issue(0, "outro")));
        // Outro campo: começa de novo.
        assert!(r.first_time(b, &issue(0, "umm")));
    }

    #[test]
    fn status_serializes_flat_with_state_tag() {
        let status = MonitorStatus {
            watch: Watch::Skipped {
                app: Some("keepassxc".into()),
                reason: Skip::ExcludedApp,
                message: "x".into(),
            },
            enabled: true,
            paused: false,
            marks: PluginStatus::Building,
        };
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["state"], "skipped");
        assert_eq!(json["reason"], "excluded_app");
        assert_eq!(json["app"], "keepassxc");
        assert_eq!(json["enabled"], true);
        assert_eq!(json["marks"]["state"], "building");
    }
}
