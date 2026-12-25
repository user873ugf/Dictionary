//! Corretor no PC inteiro (fase 8B): uma thread que, com a opção ligada,
//! pergunta ao Windows qual campo de texto está em foco e, quando o texto
//! para de mudar, verifica-o com o corretor (idioma por frase, modo estrito:
//! frases curtas sem contexto não são marcadas).
//!
//! Segurança:
//! - o texto lido fica só na memória desta thread, durante a verificação, e é
//!   descartado em seguida. Nada vai para o disco nem para o histórico (a
//!   fase 8C grava só o erro em si);
//! - não há registro de teclas: o app lê o campo em foco a cada
//!   [`POLL`], e só verifica depois que o texto fica parado;
//! - senhas, campos de cartão/código, apps excluídos e o próprio app nunca
//!   são lidos (veja `focus_text`);
//! - "Pausar corretor global" na bandeja para tudo na hora.
//!
//! Por enquanto o resultado só vai para o modo de teste (aba Corrigir), por
//! eventos: [`STATUS_EVENT`] com o estado e [`RESULT_EVENT`] com os erros de
//! cada verificação, sem a frase.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use std::collections::HashSet;

use focus_text::{FieldKey, Focus, Policy, Reader, Skip, Watcher};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::SettingsState;
use crate::overlay;
use crate::settings::MonitorSettings;

pub const STATUS_EVENT: &str = "monitor-status";
pub const RESULT_EVENT: &str = "monitor-result";

/// Intervalo entre leituras do campo em foco.
const POLL: Duration = Duration::from_millis(250);
/// Intervalo com erros sublinhados na tela.
const FAST_POLL: Duration = Duration::from_millis(200);
/// Intervalo com o corretor desligado ou pausado.
const IDLE_POLL: Duration = Duration::from_secs(1);

/// O que o corretor global está fazendo.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Watch {
    /// Desligado nas Configurações.
    Off,
    Paused,
    /// Este sistema não tem leitor (só Windows por enquanto).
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
        /// Erros sublinhados na tela agora.
        marked: usize,
        /// O app deu a posição das palavras (sem isso, não há sublinhado).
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
    pub supported: bool,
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

pub struct MonitorState {
    paused: AtomicBool,
    /// Pedido de nova verificação (dicionário pessoal ou regra mudou).
    recheck: AtomicBool,
    /// O usuário fechou o balão.
    balloon_closed: AtomicBool,
    /// O usuário clicou no selo de erros.
    badge_clicked: AtomicBool,
    status: Mutex<MonitorStatus>,
}

impl Default for MonitorState {
    fn default() -> Self {
        MonitorState {
            paused: AtomicBool::new(false),
            recheck: AtomicBool::new(false),
            balloon_closed: AtomicBool::new(false),
            badge_clicked: AtomicBool::new(false),
            status: Mutex::new(MonitorStatus {
                watch: Watch::Off,
                enabled: false,
                paused: false,
                supported: focus_text::supported(),
            }),
        }
    }
}

/// Aparência do sublinhado de cada tipo de erro (Configurações).
pub fn underline_styles<R: Runtime>(app: &AppHandle<R>) -> crate::settings::UnderlineStyles {
    app.state::<SettingsState>()
        .current
        .lock()
        .unwrap()
        .monitor
        .underline
        .clone()
        .clamped()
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
    let state = app.state::<MonitorState>();
    let paused = state.paused.load(Ordering::Relaxed);
    let snapshot = {
        let mut status = state.status.lock().unwrap();
        if status.watch == watch && status.enabled == enabled && status.paused == paused {
            return;
        }
        status.watch = watch;
        status.enabled = enabled;
        status.paused = paused;
        status.clone()
    };
    let _ = app.emit(STATUS_EVENT, snapshot);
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
    let app = app.clone();
    std::thread::Builder::new()
        .name("corretor-global".into())
        .spawn(move || run(app))
        .ok();
}

/// Última verificação do campo em foco, enquanto o texto não muda: os erros
/// (só em memória) para o sublinhado e o balão.
struct Shown {
    key: FieldKey,
    hash: u64,
    /// Texto verificado (só na memória, para as marcas acompanharem a
    /// digitação); some junto com as marcas.
    text: String,
    bounds: focus_text::Rect,
    issues: Vec<grammar_core::Issue>,
    spans: Vec<(usize, usize)>,
    /// Posição do cursor de texto na última leitura (o balão abre quando o
    /// cursor vai para dentro de um erro, ou seja, quando o usuário clica
    /// nele).
    caret: Option<Option<usize>>,
    /// Erro aberto no balão.
    balloon: Option<usize>,
    marks: Option<(focus_text::Rect, Vec<overlay::Mark>)>,
    /// O app deu a posição das palavras na última leitura.
    positions: bool,
    /// Leituras seguidas sem posição (a marca só sai depois de várias).
    misses: u8,
    /// Leituras seguidas, com o foco fora, sem achar o campo na tela.
    lost: u8,
    /// Selo mostrado: retângulo do campo e número de erros quando foi posto,
    /// e onde o selo ficou.
    badge: Option<(focus_text::Rect, usize, focus_text::Rect)>,
}

/// O foco saiu do campo (o usuário clicou fora dele, abriu um menu, foi
/// para outro app): as marcas ficam enquanto o campo continua na tela com o
/// mesmo texto. Saem quando o texto muda, a janela é minimizada ou coberta,
/// ou o campo some (depois de algumas leituras, para não piscar).
fn keep_unfocused(app: &AppHandle, reader: &Reader, shown: &mut Option<Shown>) {
    let Some(s) = shown.as_mut() else {
        return;
    };
    match reader.kept(s.key) {
        Some((hash, bounds)) if hash == s.hash => {
            s.lost = 0;
            s.bounds = bounds;
            refresh_marks(app, reader, s);
            refresh_badge(app, s);
        }
        Some(_) => {
            // O texto mudou sem o usuário estar no campo (o app o limpou).
            overlay::hide_all(app);
            *shown = None;
        }
        None => {
            s.lost = s.lost.saturating_add(1);
            if s.lost >= MAX_MISSES {
                overlay::hide_all(app);
                *shown = None;
            }
        }
    }
}

/// Põe (ou move) o selo com o número de erros no canto do campo. Aparece
/// mesmo quando o app não dá a posição das palavras.
fn refresh_badge(app: &AppHandle, shown: &mut Shown) {
    let count = shown.issues.len();
    if shown
        .badge
        .is_some_and(|(bounds, n, _)| bounds == shown.bounds && n == count)
    {
        return;
    }
    let Some(first) = shown.issues.first() else {
        return;
    };
    let placed = overlay::show_badge(
        app,
        shown.bounds,
        overlay::BadgeCount {
            count,
            category: first.category,
        },
    );
    shown.badge = placed.map(|rect| (shown.bounds, count, rect));
}

/// Estado "lendo o campo", com o que está sublinhado agora.
fn watching(app: String, control: String, shown: Option<&Shown>) -> Watch {
    Watch::Watching {
        app,
        control,
        errors: shown.map_or(0, |s| s.issues.len()),
        marked: shown
            .and_then(|s| s.marks.as_ref())
            .map_or(0, |(_, marks)| marks.len()),
        positions: shown.is_none_or(|s| s.positions),
    }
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

/// O erro termina no fim do texto, colado numa letra: é a palavra que o
/// usuário ainda está digitando ("conhe|"). Aparece sublinhado, mas não vai
/// para o histórico.
/// Desloca os erros da verificação anterior para o texto novo, enquanto o
/// usuário escreve (as marcas acompanham o texto até a próxima verificação).
/// O trecho editado é achado pelo começo e pelo fim iguais; os erros antes
/// dele ficam, os depois andam junto, e os que tocam nele saem (a palavra
/// que está sendo corrigida). Posições em unidades UTF-16.
pub fn shift_issues(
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

pub fn still_typing(text: &str, issue: &grammar_core::Issue) -> bool {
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

/// Atualiza o sublinhado e o balão do campo verificado.
fn refresh_marks(app: &AppHandle, reader: &Reader, shown: &mut Shown) {
    // A camada e o selo seguem a janela do app quando ela é arrastada.
    overlay::follow(app, reader.field_window(shown.key));
    let ocr = monitor_settings(app).ocr;
    let Some(located) = reader.locate(shown.key, &shown.spans, &shown.text, ocr) else {
        // Uma resposta perdida não apaga a marca: só várias seguidas.
        shown.misses = shown.misses.saturating_add(1);
        if shown.misses < MAX_MISSES {
            return;
        }
        // Campo sem posições (só ValuePattern): sem sublinhado.
        if shown.positions {
            eprintln!("corretor global: o app não deu a posição das palavras");
        }
        shown.positions = false;
        if shown.marks.take().is_some() {
            overlay::hide_marks(app);
        }
        return;
    };
    shown.positions = true;
    let spans: Vec<_> = located
        .rects
        .iter()
        .enumerate()
        .map(|(i, rects)| (i, shown.issues[i].category, rects.clone()))
        .collect();
    let layout = overlay::layout(shown.bounds, &spans);
    if layout.is_none() && shown.marks.is_some() {
        // Posições vazias por um instante (o app ocupado): espera confirmar.
        shown.misses = shown.misses.saturating_add(1);
        if shown.misses < MAX_MISSES {
            return;
        }
    }
    shown.misses = 0;
    if layout != shown.marks {
        // Diagnóstico no terminal (só contagens e posições, sem o texto).
        match &layout {
            Some((area, marks)) => eprintln!(
                "corretor global: {} de {} erros sublinhados, camada em {area:?}",
                marks.len(),
                shown.issues.len()
            ),
            None => eprintln!(
                "corretor global: {} erros, nenhum visível no campo {:?}",
                shown.issues.len(),
                shown.bounds
            ),
        }
        match &layout {
            Some((area, marks)) => overlay::show_marks(app, *area, marks),
            None => overlay::hide_marks(app),
        }
        shown.marks = layout;
    }
    // Balão: só quando o cursor muda de lugar (um clique), não logo depois
    // da verificação, com o cursor no fim do texto que acabou de digitar.
    let caret = located.caret;
    let moved = shown.caret.is_some_and(|before| before != caret);
    shown.caret = Some(caret);
    let target = caret.and_then(|c| focus_text::span_at(&shown.spans, c));
    match target {
        Some(i) if moved && shown.balloon != Some(i) => {
            if let Some(word) = located.rects[i].first() {
                overlay::show_balloon(app, &shown.issues, i, *word);
                shown.balloon = Some(i);
            }
        }
        None if moved && shown.balloon.is_some() => {
            overlay::hide_balloon(app);
            shown.balloon = None;
        }
        _ => {}
    }
}

/// Maior número de erros sublinhados num campo (cada um custa algumas
/// chamadas à UI Automation por leitura).
const MAX_MARKS: usize = 40;

/// Leituras seguidas sem o campo ou sem as posições antes de tirar a marca
/// (cerca de 1 s): uma resposta lenta do app não faz o sublinhado piscar.
const MAX_MISSES: u8 = 4;

fn run(app: AppHandle) {
    let mut reader: Option<Result<Reader, String>> = None;
    let mut watcher = Watcher::new(Duration::from_millis(1500));
    let mut last_settings: Option<MonitorSettings> = None;
    let mut shown: Option<Shown> = None;
    let mut recorded = Recorded::default();
    let own_pid = std::process::id();
    let clear = |shown: &mut Option<Shown>| {
        if shown.take().is_some() {
            overlay::hide_all(&app);
        }
    };
    loop {
        let settings = monitor_settings(&app);
        let state = app.state::<MonitorState>();
        if last_settings.as_ref() != Some(&settings) || state.recheck.swap(false, Ordering::Relaxed)
        {
            watcher.reset();
            watcher.idle = Duration::from_millis(settings.idle_ms.clamp(300, 10_000));
            last_settings = Some(settings.clone());
            clear(&mut shown);
        }
        if state.balloon_closed.swap(false, Ordering::Relaxed)
            && let Some(s) = shown.as_mut()
        {
            // Fechado pelo usuário: só reabre quando o cursor mudar.
            s.balloon = s
                .caret
                .flatten()
                .and_then(|c| focus_text::span_at(&s.spans, c));
        }
        if state.badge_clicked.swap(false, Ordering::Relaxed)
            && let Some(s) = shown.as_mut()
            && let Some((_, _, rect)) = s.badge
        {
            // Clique no selo: o balão abre no primeiro erro, ao lado do selo.
            overlay::show_balloon(&app, &s.issues, 0, rect);
            s.balloon = Some(0);
        }
        if !settings.enabled {
            // Solta a conexão com a UI Automation enquanto estiver desligado.
            reader = None;
            clear(&mut shown);
            set_watch(&app, Watch::Off, false);
            std::thread::sleep(IDLE_POLL);
            continue;
        }
        if state.paused.load(Ordering::Relaxed) {
            watcher.forget();
            clear(&mut shown);
            set_watch(&app, Watch::Paused, true);
            std::thread::sleep(IDLE_POLL);
            continue;
        }
        let r = reader.get_or_insert_with(Reader::new);
        let r = match r {
            Ok(r) => r,
            Err(message) => {
                set_watch(
                    &app,
                    Watch::Unsupported {
                        message: message.clone(),
                    },
                    true,
                );
                std::thread::sleep(IDLE_POLL);
                continue;
            }
        };
        let policy = Policy {
            excluded_apps: settings.excluded_apps.clone(),
            own_pid,
            max_chars: focus_text::MAX_CHARS,
        };
        match r.read(&policy) {
            Ok(Focus::Nothing) => {
                watcher.forget();
                keep_unfocused(&app, r, &mut shown);
                set_watch(&app, Watch::Idle, true);
            }
            Ok(Focus::Skipped {
                app: _,
                reason: Skip::OwnApp,
            }) => {
                // Foco no próprio Dicionário (o balão, a janela principal):
                // o sublinhado some, mas os erros ficam para quando o usuário
                // voltar ao mesmo campo, sem verificar de novo.
                if let Some(s) = shown.as_mut()
                    && s.marks.take().is_some()
                {
                    overlay::hide_marks(&app);
                }
                set_watch(
                    &app,
                    Watch::Skipped {
                        app: None,
                        reason: Skip::OwnApp,
                        message: Skip::OwnApp.describe().into(),
                    },
                    true,
                );
            }
            Ok(Focus::Skipped { app: owner, reason }) => {
                watcher.forget();
                keep_unfocused(&app, r, &mut shown);
                set_watch(
                    &app,
                    Watch::Skipped {
                        app: owner.map(|a| a.process),
                        reason,
                        message: reason.describe().into(),
                    },
                    true,
                );
            }
            Ok(Focus::Field(field)) => {
                let name = field.app.process.clone();
                let control = field.control.to_string();
                let hash = focus_text::text_hash(&field.text);
                // Outro campo: as marcas saem. Mesmo campo com o texto mudado
                // (o usuário está escrevendo): as marcas acompanham o texto
                // até a próxima verificação, sem a palavra sendo editada.
                if shown.as_ref().is_some_and(|s| s.key != field.key) {
                    clear(&mut shown);
                }
                if let Some(s) = shown.as_mut()
                    && s.hash != hash
                {
                    let issues = shift_issues(&s.text, &field.text, std::mem::take(&mut s.issues));
                    s.issues = issues
                        .into_iter()
                        .filter(|i| !still_typing(&field.text, i))
                        .collect();
                    s.spans = s.issues.iter().map(|i| (i.offset, i.length)).collect();
                    s.text = field.text.clone();
                    s.hash = hash;
                    if s.balloon.take().is_some() {
                        overlay::hide_balloon(&app);
                    }
                    if s.issues.is_empty() {
                        clear(&mut shown);
                    }
                }
                if let Some(s) = shown.as_mut() {
                    s.bounds = field.bounds;
                    refresh_marks(&app, r, s);
                    refresh_badge(&app, s);
                }
                set_watch(
                    &app,
                    watching(name.clone(), control.clone(), shown.as_ref()),
                    true,
                );
                if watcher.observe(field.key, hash, Instant::now()) && !field.text.trim().is_empty()
                {
                    set_watch(&app, Watch::Checking { app: name.clone() }, true);
                    let chars = field.text.chars().count();
                    let key = field.key;
                    let bounds = field.bounds;
                    let text = field.text;
                    // O texto vai para o corretor e é descartado no fim deste bloco.
                    match crate::grammar::check_blocking(&app, text.clone(), None, false) {
                        Ok(response) => {
                            let mut result = response.result;
                            for issue in &mut result.issues {
                                issue.sentence.clear();
                            }
                            record_errors(&app, &text, key, &result.issues, &mut recorded);
                            let _ = app.emit(
                                RESULT_EVENT,
                                MonitorResult {
                                    app: name.clone(),
                                    control: control.clone(),
                                    at_ms: now_ms(),
                                    elapsed_ms: response.elapsed_ms,
                                    chars,
                                    languages: result
                                        .spans
                                        .iter()
                                        .map(|s| s.language.clone())
                                        .collect(),
                                    issues: result.issues.clone(),
                                },
                            );
                            // Tipos desmarcados em Configurações não aparecem na tela.
                            let styles = underline_styles(&app);
                            // A palavra ainda sendo digitada (no fim do texto)
                            // só é marcada quando o usuário sai dela.
                            let issues: Vec<_> = result
                                .issues
                                .into_iter()
                                .filter(|i| styles.get(i.category).visible)
                                .filter(|i| !still_typing(&text, i))
                                .take(MAX_MARKS)
                                .collect();
                            if issues.is_empty() {
                                clear(&mut shown);
                            } else {
                                // Mesmo campo: reaproveita o que já está na
                                // tela, para as marcas não piscarem a cada
                                // verificação.
                                let old = shown.take().filter(|s| s.key == key);
                                if old.as_ref().is_some_and(|o| o.balloon.is_some()) {
                                    overlay::hide_balloon(&app);
                                }
                                let mut s = Shown {
                                    key,
                                    hash,
                                    text: text.clone(),
                                    bounds,
                                    spans: issues.iter().map(|i| (i.offset, i.length)).collect(),
                                    issues,
                                    caret: old.as_ref().and_then(|o| o.caret),
                                    balloon: None,
                                    marks: old.as_ref().and_then(|o| o.marks.clone()),
                                    positions: true,
                                    misses: 0,
                                    lost: 0,
                                    badge: old.as_ref().and_then(|o| o.badge),
                                };
                                refresh_marks(&app, r, &mut s);
                                refresh_badge(&app, &mut s);
                                shown = Some(s);
                            }
                            set_watch(&app, watching(name, control, shown.as_ref()), true);
                        }
                        Err(message) => set_watch(&app, Watch::Error { message }, true),
                    }
                }
            }
            Err(message) => {
                watcher.forget();
                keep_unfocused(&app, r, &mut shown);
                set_watch(&app, Watch::Error { message }, true);
            }
        }
        // Mais rápido com erros na tela, para o balão abrir logo após o clique.
        std::thread::sleep(if shown.is_some() { FAST_POLL } else { POLL });
    }
}

/// O balão foi fechado pelo usuário.
pub fn balloon_closed(app: &AppHandle) {
    app.state::<MonitorState>()
        .balloon_closed
        .store(true, Ordering::Relaxed);
}

/// O usuário clicou no selo de erros.
pub fn badge_clicked(app: &AppHandle) {
    app.state::<MonitorState>()
        .badge_clicked
        .store(true, Ordering::Relaxed);
}

/// Verifica de novo o campo em foco (depois de mudar o dicionário pessoal
/// ou desligar uma regra pelo balão).
#[tauri::command]
pub fn monitor_recheck(app: AppHandle) {
    let state = app.state::<MonitorState>();
    state.recheck.store(true, Ordering::Relaxed);
    overlay::hide_balloon(&app);
}

pub fn status(app: &AppHandle) -> MonitorStatus {
    app.state::<MonitorState>().status.lock().unwrap().clone()
}

/// Pausa ou retoma (bandeja e modo de teste). A pausa vale até retomar ou
/// fechar o app.
pub fn set_paused(app: &AppHandle, paused: bool) -> MonitorStatus {
    let state = app.state::<MonitorState>();
    state.paused.store(paused, Ordering::Relaxed);
    crate::tray::set_monitor_paused(app, paused);
    if paused {
        overlay::hide_all(app);
    }
    let snapshot = {
        let mut status = state.status.lock().unwrap();
        status.paused = paused;
        if status.enabled {
            status.watch = if paused { Watch::Paused } else { Watch::Idle };
        }
        status.clone()
    };
    let _ = app.emit(STATUS_EVENT, snapshot.clone());
    snapshot
}

pub fn toggle_paused(app: &AppHandle) {
    let paused = app.state::<MonitorState>().paused.load(Ordering::Relaxed);
    set_paused(app, !paused);
}

#[tauri::command]
pub fn monitor_status(app: AppHandle) -> MonitorStatus {
    status(&app)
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
                app: Some("KeePass.exe".into()),
                reason: Skip::ExcludedApp,
                message: "x".into(),
            },
            enabled: true,
            paused: false,
            supported: true,
        };
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["state"], "skipped");
        assert_eq!(json["reason"], "excluded_app");
        assert_eq!(json["app"], "KeePass.exe");
        assert_eq!(json["enabled"], true);
    }
}
