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

use focus_text::{Focus, Policy, Reader, Skip, Watcher};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::SettingsState;
use crate::settings::MonitorSettings;

pub const STATUS_EVENT: &str = "monitor-status";
pub const RESULT_EVENT: &str = "monitor-result";

/// Intervalo entre leituras do campo em foco.
const POLL: Duration = Duration::from_millis(400);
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

fn monitor_settings<R: Runtime>(app: &AppHandle<R>) -> MonitorSettings {
    app.state::<SettingsState>()
        .current
        .lock()
        .unwrap()
        .monitor
        .clone()
}

/// Muda o estado e avisa as janelas (só quando muda de fato).
fn set_watch<R: Runtime>(app: &AppHandle<R>, watch: Watch, enabled: bool) {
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
pub fn start<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    std::thread::Builder::new()
        .name("corretor-global".into())
        .spawn(move || run(app))
        .ok();
}

fn run<R: Runtime>(app: AppHandle<R>) {
    let mut reader: Option<Result<Reader, String>> = None;
    let mut watcher = Watcher::new(Duration::from_millis(1500));
    let mut last_settings: Option<MonitorSettings> = None;
    let own_pid = std::process::id();
    loop {
        let settings = monitor_settings(&app);
        if last_settings.as_ref() != Some(&settings) {
            watcher.reset();
            watcher.idle = Duration::from_millis(settings.idle_ms.clamp(300, 10_000));
            last_settings = Some(settings.clone());
        }
        if !settings.enabled {
            // Solta a conexão com a UI Automation enquanto estiver desligado.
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
                let name = field.app.process.clone();
                let control = field.control.to_string();
                set_watch(
                    &app,
                    Watch::Watching {
                        app: name.clone(),
                        control: control.clone(),
                    },
                    true,
                );
                let hash = focus_text::text_hash(&field.text);
                if watcher.observe(field.key, hash, Instant::now()) && !field.text.trim().is_empty()
                {
                    set_watch(&app, Watch::Checking { app: name.clone() }, true);
                    let chars = field.text.chars().count();
                    // O texto sai daqui para o corretor e não volta.
                    match crate::grammar::check_blocking(&app, field.text, None, false) {
                        Ok(response) => {
                            let result = response.result;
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
                                        .into_iter()
                                        .map(|s| s.language)
                                        .collect(),
                                    issues: result
                                        .issues
                                        .into_iter()
                                        .map(|mut i| {
                                            i.sentence.clear();
                                            i
                                        })
                                        .collect(),
                                },
                            );
                            set_watch(&app, Watch::Watching { app: name, control }, true);
                        }
                        Err(message) => set_watch(&app, Watch::Error { message }, true),
                    }
                }
            }
            Err(message) => {
                watcher.forget();
                set_watch(&app, Watch::Error { message }, true);
            }
        }
        std::thread::sleep(POLL);
    }
}

pub fn status<R: Runtime>(app: &AppHandle<R>) -> MonitorStatus {
    app.state::<MonitorState>().status.lock().unwrap().clone()
}

/// Pausa ou retoma (bandeja e modo de teste). A pausa vale até retomar ou
/// fechar o app.
pub fn set_paused<R: Runtime>(app: &AppHandle<R>, paused: bool) -> MonitorStatus {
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

pub fn toggle_paused<R: Runtime>(app: &AppHandle<R>) {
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
