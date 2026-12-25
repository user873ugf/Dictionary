//! Corretor no PC inteiro: uma thread que, com a opção ligada, pergunta ao
//! leitor (`focus_text`) qual campo de texto está em foco e, quando o texto
//! para de mudar, verifica-o com o corretor (idioma por frase, modo estrito:
//! frases curtas sem contexto não são marcadas).
//!
//! O leitor AT-SPI e o desenho das marcas pelo plugin do Hyprland ainda não
//! existem no app; até lá o estado é [`Watch::Unsupported`].
//!
//! Segurança:
//! - o texto lido fica só na memória desta thread, durante a verificação, e é
//!   descartado em seguida. Nada vai para o disco; o histórico recebe só o
//!   erro em si;
//! - não há registro de teclas: o texto vem da acessibilidade, e só é
//!   verificado depois que fica parado;
//! - senhas, campos de cartão/código, apps excluídos e o próprio app nunca
//!   são lidos (veja `focus_text`);
//! - "Pausar corretor global" na bandeja para tudo na hora.
//!
//! O resultado vai para o painel da aba Corrigir, por eventos:
//! [`STATUS_EVENT`] com o estado e [`RESULT_EVENT`] com os erros de cada
//! verificação, sem a frase.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use std::collections::HashSet;

use focus_text::{Field, FieldKey, Focus, Policy, Reader, Skip, Watcher};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::SettingsState;
use crate::settings::MonitorSettings;

pub const STATUS_EVENT: &str = "monitor-status";
pub const RESULT_EVENT: &str = "monitor-result";

/// Intervalo entre leituras do campo em foco.
const POLL: Duration = Duration::from_millis(250);
/// Intervalo com o corretor desligado ou pausado.
const IDLE_POLL: Duration = Duration::from_secs(1);

/// O que o corretor global está fazendo.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Watch {
    /// Desligado nas Configurações.
    Off,
    Paused,
    /// Ainda não há leitor.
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
    status: Mutex<MonitorStatus>,
}

impl Default for MonitorState {
    fn default() -> Self {
        MonitorState {
            paused: AtomicBool::new(false),
            status: Mutex::new(MonitorStatus {
                watch: Watch::Off,
                enabled: false,
                paused: false,
                supported: focus_text::supported(),
            }),
        }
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
/// usuário ainda está digitando ("conhe|"). Não vai para o
/// histórico.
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

fn run(app: AppHandle) {
    let mut reader: Option<Result<Reader, String>> = None;
    let mut watcher = Watcher::new(Duration::from_millis(1500));
    let mut last_settings: Option<MonitorSettings> = None;
    let mut recorded = Recorded::default();
    // Campo da última verificação e quantos erros ela achou.
    let mut found: Option<(FieldKey, usize)> = None;
    let own_pid = std::process::id();
    loop {
        let settings = monitor_settings(&app);
        if last_settings.as_ref() != Some(&settings) {
            watcher.reset();
            watcher.idle = Duration::from_millis(settings.idle_ms.clamp(300, 10_000));
            last_settings = Some(settings.clone());
        }
        if !settings.enabled {
            // Solta a conexão com a acessibilidade enquanto estiver desligado.
            reader = None;
            set_watch(&app, Watch::Off, false);
            std::thread::sleep(IDLE_POLL);
            continue;
        }
        if app.state::<MonitorState>().paused.load(Ordering::Relaxed) {
            watcher.forget();
            set_watch(&app, Watch::Paused, true);
            std::thread::sleep(IDLE_POLL);
            continue;
        }
        let r = match reader.get_or_insert_with(Reader::new) {
            Ok(r) => r,
            Err(message) => {
                let message = message.clone();
                set_watch(&app, Watch::Unsupported { message }, true);
                std::thread::sleep(IDLE_POLL);
                continue;
            }
        };
        let policy = Policy {
            excluded_apps: settings.excluded_apps,
            own_pid,
            max_chars: focus_text::MAX_CHARS,
        };
        match r.read(&policy) {
            Ok(Focus::Nothing) => {
                watcher.forget();
                set_watch(&app, Watch::Idle, true);
            }
            Ok(Focus::Skipped { app: owner, reason }) => {
                watcher.forget();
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
                let hash = focus_text::text_hash(&field.text);
                let due = watcher.observe(field.key, hash, Instant::now());
                if due && !field.text.trim().is_empty() {
                    let name = field.app.process.clone();
                    set_watch(&app, Watch::Checking { app: name }, true);
                    match check(&app, &field, &mut recorded) {
                        Ok(errors) => found = Some((field.key, errors)),
                        Err(message) => {
                            set_watch(&app, Watch::Error { message }, true);
                            std::thread::sleep(POLL);
                            continue;
                        }
                    }
                }
                let errors = found.map_or(0, |(key, n)| if key == field.key { n } else { 0 });
                set_watch(
                    &app,
                    Watch::Watching {
                        app: field.app.process,
                        control: field.control.to_string(),
                        errors,
                    },
                    true,
                );
            }
            Err(message) => {
                watcher.forget();
                set_watch(&app, Watch::Error { message }, true);
            }
        }
        std::thread::sleep(POLL);
    }
}

/// Verifica o texto do campo, grava os erros novos no histórico e avisa o
/// painel. Devolve quantos erros achou.
fn check(app: &AppHandle, field: &Field, recorded: &mut Recorded) -> Result<usize, String> {
    let response = crate::grammar::check_blocking(app, field.text.clone(), None, false)?;
    let mut result = response.result;
    for issue in &mut result.issues {
        issue.sentence.clear();
    }
    record_errors(app, &field.text, field.key, &result.issues, recorded);
    let errors = result.issues.len();
    let _ = app.emit(
        RESULT_EVENT,
        MonitorResult {
            app: field.app.process.clone(),
            control: field.control.to_string(),
            at_ms: now_ms(),
            elapsed_ms: response.elapsed_ms,
            chars: field.text.chars().count(),
            languages: result.spans.iter().map(|s| s.language.clone()).collect(),
            issues: result.issues,
        },
    );
    Ok(errors)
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
            supported: true,
        };
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["state"], "skipped");
        assert_eq!(json["reason"], "excluded_app");
        assert_eq!(json["app"], "keepassxc");
        assert_eq!(json["enabled"], true);
    }
}
