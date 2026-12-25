//! O plugin do Hyprland que desenha as marcas (`plugin-hyprland/`): compila,
//! carrega e conversa com ele.
//!
//! Um plugin só serve para a versão do Hyprland em que foi compilado. Por isso o
//! app leva o código-fonte junto e compila no computador do usuário, uma vez por
//! versão. O resultado fica na pasta de dados, com o nome da versão.
//!
//! Se o Hyprland cair logo depois de ligar o plugin, o app não insiste: na
//! próxima sessão ele espera o usuário mandar tentar de novo.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

use hypr::Hyprland;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{desktop, monitor};

/// Nome dos eventos que o plugin manda.
pub const EVENT: &str = "dicionario";

const NAME: &str = "dicionario-marcas";
const SOURCES: [(&str, &str); 3] = [
    ("main.cpp", include_str!("../../plugin-hyprland/main.cpp")),
    (
        "marcas.cpp",
        include_str!("../../plugin-hyprland/marcas.cpp"),
    ),
    (
        "marcas.hpp",
        include_str!("../../plugin-hyprland/marcas.hpp"),
    ),
];
/// As mesmas do `plugin-hyprland/Makefile`.
const PACKAGES: [&str; 8] = [
    "pixman-1",
    "libdrm",
    "hyprland",
    "pangocairo",
    "libinput",
    "libudev",
    "wayland-server",
    "xkbcommon",
];

/// Se o Hyprland aguentar este tempo com o plugin, a culpa de uma queda não é
/// dele.
const TRIAL: Duration = Duration::from_secs(20);
const TRIAL_FILE: &str = "em-teste";
const LOADED_FILE: &str = "carregado";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PluginStatus {
    /// Ainda não foi preciso.
    #[default]
    Off,
    /// Compilando (uma vez por versão do Hyprland).
    Building,
    Ready,
    Error {
        message: String,
    },
}

#[derive(Default)]
pub struct PluginState(Mutex<PluginStatus>);

/// O que o usuário fez em cima das marcas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginEvent {
    /// Clicou numa palavra marcada: janela e número do erro.
    Mark { window: String, index: usize },
    /// Clicou no selo.
    Badge { window: String },
    /// O texto pode ter saído de baixo das marcas (rolou, ou a janela mudou de
    /// tamanho), e o plugin as escondeu.
    Moved { window: String },
}

pub fn parse_event(data: &str) -> Option<PluginEvent> {
    let mut parts = data.split(',');
    let kind = parts.next()?;
    let window = parts.next()?.to_string();
    match kind {
        "marca" => Some(PluginEvent::Mark {
            window,
            index: parts.next()?.parse().ok()?,
        }),
        "selo" => Some(PluginEvent::Badge { window }),
        "rolou" | "mudou" => Some(PluginEvent::Moved { window }),
        _ => None,
    }
}

pub fn status(app: &AppHandle) -> PluginStatus {
    app.state::<PluginState>().0.lock().unwrap().clone()
}

fn set_status(app: &AppHandle, status: PluginStatus) {
    *app.state::<PluginState>().0.lock().unwrap() = status;
    monitor::emit_status(app);
    monitor::wake(app);
}

/// Liga o plugin, se ainda não está ligado. Compilar demora, então vai numa
/// thread à parte.
pub fn ensure(app: &AppHandle) {
    {
        let state = app.state::<PluginState>();
        let mut status = state.0.lock().unwrap();
        if *status != PluginStatus::Off {
            return;
        }
        *status = PluginStatus::Building;
    }
    monitor::emit_status(app);
    let app = app.clone();
    std::thread::spawn(move || {
        let status = match prepare(&app) {
            Ok(()) => PluginStatus::Ready,
            Err(message) => {
                eprintln!("plugin das marcas: {message}");
                PluginStatus::Error { message }
            }
        };
        set_status(&app, status);
    });
}

/// "Tentar de novo", no painel.
#[tauri::command]
pub fn marks_retry(app: AppHandle) -> Result<(), String> {
    let dir = folder(&app)?;
    let _ = std::fs::remove_file(dir.join(TRIAL_FILE));
    set_status(&app, PluginStatus::Off);
    ensure(&app);
    Ok(())
}

/// Manda um comando ao plugin.
pub fn send(app: &AppHandle, command: &str) -> Result<(), String> {
    let hypr = desktop::hyprland(app).ok_or("fora do Hyprland")?;
    match hypr.request(&format!("dicionario {command}"))?.trim() {
        "ok" => Ok(()),
        // O plugin foi desligado por fora: liga de novo na próxima volta.
        "unknown request" => {
            set_status(app, PluginStatus::Off);
            Err("o plugin não está ligado".into())
        }
        error => Err(error.to_string()),
    }
}

fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|d| d.join("plugin-hyprland"))
        .map_err(|e| e.to_string())
}

/// Versão do plugin: muda com o código dele e com o Hyprland.
fn build_id(version: &hypr::Version) -> String {
    let mut h = DefaultHasher::new();
    SOURCES.hash(&mut h);
    (&version.version, &version.commit, &version.abi_hash).hash(&mut h);
    format!("{:016x}", h.finish())
}

fn prepare(app: &AppHandle) -> Result<(), String> {
    let hypr = desktop::hyprland(app).ok_or("As marcas nas janelas só funcionam no Hyprland.")?;
    let dir = folder(app)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let id = build_id(&hypr.version()?);
    if loaded_version(&hypr)? == Some(id.clone()) {
        // Se o app caiu, as marcas de antes ainda estão na tela.
        let _ = hypr.request("dicionario limpar");
        return Ok(());
    }
    let session = hypr.signature();
    if crashed_before(&dir, &id, &session) {
        return Err(
            "O Hyprland fechou logo depois de ligar as marcas da última vez, então elas ficaram \
             desligadas por segurança."
                .into(),
        );
    }

    let library = dir.join(format!("{NAME}-{id}.so"));
    if !library.exists() {
        clean(&dir);
        build(&dir, &library, &id)?;
    }
    unload(&hypr, &dir)?;
    load(&hypr, &dir, &library, &id, &session)
}

/// Versão do plugin que está ligado no Hyprland, se há um.
fn loaded_version(hypr: &Hyprland) -> Result<Option<String>, String> {
    #[derive(serde::Deserialize)]
    struct Plugin {
        name: String,
        version: String,
    }
    let answer = hypr.request("j/plugin list")?;
    let plugins: Vec<Plugin> = serde_json::from_str(&answer).unwrap_or_default();
    Ok(plugins
        .into_iter()
        .find(|p| p.name == NAME)
        .map(|p| p.version))
}

fn crashed_before(dir: &Path, id: &str, session: &str) -> bool {
    std::fs::read_to_string(dir.join(TRIAL_FILE)).is_ok_and(|text| was_crash(&text, id, session))
}

/// Sobrou o aviso de teste desta mesma versão, e de outra sessão: o Hyprland
/// fechou antes de o teste acabar.
fn was_crash(trial: &str, id: &str, session: &str) -> bool {
    trial
        .split_once(' ')
        .is_some_and(|(trial_id, trial_session)| trial_id == id && trial_session.trim() != session)
}

/// Apaga o que foi compilado para outras versões.
fn clean(dir: &Path) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.path().extension().is_some_and(|e| e == "so") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn build(dir: &Path, library: &Path, id: &str) -> Result<(), String> {
    let source = dir.join("fonte");
    std::fs::create_dir_all(&source).map_err(|e| e.to_string())?;
    for (name, text) in SOURCES {
        std::fs::write(source.join(name), text).map_err(|e| e.to_string())?;
    }

    let missing = |program: &str| {
        format!(
            "Para desenhar as marcas falta o {program}. Instale com: sudo pacman -S --needed base-devel"
        )
    };
    let flags = Command::new("pkg-config")
        .arg("--cflags")
        .args(PACKAGES)
        .output()
        .map_err(|_| missing("pkg-config"))?;
    if !flags.status.success() {
        return Err(format!(
            "Faltam arquivos do Hyprland para compilar as marcas: {}",
            last_lines(&flags.stderr)
        ));
    }

    let temporary = library.with_extension("tmp");
    let output = Command::new("nice")
        .arg("g++")
        .args(["-O2", "-shared", "-fPIC", "-std=c++2b", "-fno-gnu-unique"])
        .arg(format!("-DVERSAO=\"{id}\""))
        .args(["main.cpp", "marcas.cpp", "-o"])
        .arg(&temporary)
        .args(String::from_utf8_lossy(&flags.stdout).split_whitespace())
        .current_dir(&source)
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.code() == Some(127) {
        return Err(missing("g++"));
    }
    if !output.status.success() {
        return Err(format!(
            "As marcas não compilaram nesta versão do Hyprland: {}",
            compiler_error(&output.stderr)
        ));
    }
    std::fs::rename(&temporary, library).map_err(|e| e.to_string())
}

/// Primeira linha de erro do compilador.
fn compiler_error(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    text.lines()
        .find(|l| l.contains("error:"))
        .map_or_else(|| last_lines(stderr), str::to_string)
}

fn last_lines(output: &[u8]) -> String {
    let text = String::from_utf8_lossy(output);
    let lines: Vec<&str> = text.lines().rev().take(3).collect();
    lines.into_iter().rev().collect::<Vec<_>>().join(" ")
}

/// Desliga a versão anterior que este app ligou.
fn unload(hypr: &Hyprland, dir: &Path) -> Result<(), String> {
    if loaded_version(hypr)?.is_none() {
        return Ok(());
    }
    if let Ok(path) = std::fs::read_to_string(dir.join(LOADED_FILE)) {
        let _ = hypr.request(&format!("plugin unload {}", path.trim()));
    }
    match loaded_version(hypr)? {
        None => Ok(()),
        Some(_) => Err(
            "Uma versão antiga do plugin das marcas está ligada. Saia da sessão do Hyprland e \
             entre de novo."
                .into(),
        ),
    }
}

fn load(
    hypr: &Hyprland,
    dir: &Path,
    library: &Path,
    id: &str,
    session: &str,
) -> Result<(), String> {
    let trial = dir.join(TRIAL_FILE);
    std::fs::write(&trial, format!("{id} {session}")).map_err(|e| e.to_string())?;
    let answer = hypr.request_for(
        &format!("plugin load {}", library.display()),
        Duration::from_secs(10),
    );
    match loaded_version(hypr) {
        Ok(Some(version)) if version == id => {}
        _ => {
            let _ = std::fs::remove_file(&trial);
            return Err(format!(
                "O Hyprland não aceitou o plugin das marcas: {}",
                answer.unwrap_or_else(|e| e).trim()
            ));
        }
    }
    let _ = std::fs::write(dir.join(LOADED_FILE), library.display().to_string());
    let hypr = hypr.clone();
    std::thread::spawn(move || {
        std::thread::sleep(TRIAL);
        // Ainda responde: não caiu.
        if hypr.request("version").is_ok() {
            let _ = std::fs::remove_file(trial);
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_from_the_plugin() {
        assert_eq!(
            parse_event("marca,0x55d0,3"),
            Some(PluginEvent::Mark {
                window: "0x55d0".into(),
                index: 3
            })
        );
        assert_eq!(
            parse_event("selo,0x55d0"),
            Some(PluginEvent::Badge {
                window: "0x55d0".into()
            })
        );
        let moved = Some(PluginEvent::Moved {
            window: "0x55d0".into(),
        });
        assert_eq!(parse_event("rolou,0x55d0"), moved);
        assert_eq!(parse_event("mudou,0x55d0"), moved);
        assert_eq!(parse_event("marca,0x55d0"), None);
        assert_eq!(parse_event("outra,1"), None);
    }

    #[test]
    fn a_new_hyprland_means_a_new_build() {
        let version = |commit: &str| hypr::Version {
            version: "0.57.2".into(),
            commit: commit.into(),
            abi_hash: "x".into(),
        };
        assert_eq!(build_id(&version("a")), build_id(&version("a")));
        assert_ne!(build_id(&version("a")), build_id(&version("b")));
    }

    #[test]
    fn crash_guard_ignores_the_same_session_and_other_builds() {
        assert!(was_crash("abc sessao1", "abc", "sessao2"));
        assert!(!was_crash("abc sessao1", "abc", "sessao1"));
        assert!(!was_crash("velho sessao1", "abc", "sessao2"));
        assert!(!was_crash("", "abc", "sessao2"));
    }

    #[test]
    fn packages_match_the_makefile() {
        let makefile = include_str!("../../plugin-hyprland/Makefile");
        assert!(makefile.contains(&format!("DEPS = {}", PACKAGES.join(" "))));
    }
}
