//! Início junto com o sistema, por um serviço do systemd do usuário.
//!
//! O Hyprland não abre os programas da pasta `autostart` sozinho, e o app não
//! mexe no `hyprland.lua` do usuário. O systemd do usuário começa no login,
//! antes do Hyprland; por isso `dicionario --autostart` espera a sessão
//! aparecer ([`wait_for_session`]) e só então abre. Quando a sessão fecha, o app
//! cai junto e o systemd o põe de novo à espera da próxima.

use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use hypr::Hyprland;

use crate::AUTOSTART_ARG;

const UNIT: &str = "dicionario.service";
const WANTS: &str = "default.target.wants";

/// Pasta dos serviços do usuário.
fn units_dir() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
    Some(config.join("systemd/user"))
}

fn unit_text(program: &Path) -> String {
    // No systemd, `%` e `$` têm significado próprio, e as aspas seguram espaços.
    let program = program
        .display()
        .to_string()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%")
        .replace('$', "$$");
    format!(
        "[Unit]\n\
         Description=Dicionário e tradutor (na bandeja)\n\
         StartLimitIntervalSec=0\n\
         \n\
         [Service]\n\
         ExecStart=\"{program}\" {AUTOSTART_ARG}\n\
         Restart=on-failure\n\
         RestartSec=3\n\
         \n\
         [Install]\n\
         WantedBy=default.target\n"
    )
}

pub fn is_enabled() -> bool {
    units_dir().is_some_and(|dir| dir.join(WANTS).join(UNIT).is_symlink())
}

/// Liga ou desliga. Vale a partir do próximo login.
pub fn set(enabled: bool) -> Result<(), String> {
    let dir = units_dir().ok_or("não achei a pasta de configuração")?;
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let changed = write(&dir, enabled.then_some(program.as_path())).map_err(|e| e.to_string())?;
    if changed {
        let _ = Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .status();
    }
    Ok(())
}

/// Escreve (ou apaga) o serviço. Devolve se algo mudou.
fn write(dir: &Path, program: Option<&Path>) -> io::Result<bool> {
    let unit = dir.join(UNIT);
    let link = dir.join(WANTS).join(UNIT);
    let Some(program) = program else {
        let mut changed = false;
        for path in [link, unit] {
            match std::fs::remove_file(path) {
                Ok(()) => changed = true,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        return Ok(changed);
    };
    let text = unit_text(program);
    if link.is_symlink() && std::fs::read_to_string(&unit).is_ok_and(|old| old == text) {
        return Ok(false);
    }
    std::fs::create_dir_all(dir.join(WANTS))?;
    std::fs::write(&unit, text)?;
    if !link.is_symlink() {
        symlink(Path::new("..").join(UNIT), &link)?;
    }
    Ok(true)
}

/// Espera o Hyprland abrir e assume o ambiente dele. Chame no começo do
/// programa, antes de abrir qualquer thread.
pub fn wait_for_session() {
    if Hyprland::current().is_some() {
        return;
    }
    let (hypr, pid, display) = loop {
        if let Some(hypr) = Hyprland::find()
            && let Some((pid, display)) = hypr.lock()
        {
            break (hypr, pid, display);
        }
        std::thread::sleep(Duration::from_secs(1));
    };
    let inherited = std::fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
    let missing: Vec<(String, String)> = parse_environ(&inherited)
        .filter(|(name, _)| std::env::var_os(name).is_none())
        .collect();
    // SAFETY: nenhuma outra thread existe ainda.
    unsafe {
        for (name, value) in missing {
            std::env::set_var(name, value);
        }
        std::env::set_var("HYPRLAND_INSTANCE_SIGNATURE", hypr.signature());
        std::env::set_var("WAYLAND_DISPLAY", display);
        std::env::set_var("XDG_SESSION_TYPE", "wayland");
        std::env::set_var("XDG_CURRENT_DESKTOP", "Hyprland");
    }
}

fn parse_environ(bytes: &[u8]) -> impl Iterator<Item = (String, String)> {
    bytes.split(|b| *b == 0).filter_map(|entry| {
        let (name, value) = std::str::from_utf8(entry).ok()?.split_once('=')?;
        (!name.is_empty()).then(|| (name.to_string(), value.to_string()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_is_written_and_removed() {
        let dir = std::env::temp_dir().join(format!("dicionario-unit-{}", std::process::id()));
        let program = Path::new("/opt/meu app/dicionario");
        assert!(write(&dir, Some(program)).unwrap());
        let link = dir.join(WANTS).join(UNIT);
        let text = std::fs::read_to_string(&link).unwrap();
        assert!(text.contains("ExecStart=\"/opt/meu app/dicionario\" --autostart\n"));
        // De novo, sem mudança.
        assert!(!write(&dir, Some(program)).unwrap());
        // O programa mudou de pasta.
        assert!(write(&dir, Some(Path::new("/usr/bin/dicionario"))).unwrap());
        assert!(write(&dir, None).unwrap());
        assert!(!link.is_symlink());
        assert!(!write(&dir, None).unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn special_characters_in_the_path() {
        let text = unit_text(Path::new("/a%b/$c/\"d\""));
        assert!(text.contains(r#"ExecStart="/a%%b/$$c/\"d\"" --autostart"#));
    }

    #[test]
    fn environment_of_another_process() {
        let vars: Vec<_> = parse_environ(b"A=1\0B=x=y\0lixo\0\0").collect();
        assert_eq!(
            vars,
            [
                ("A".to_string(), "1".to_string()),
                ("B".to_string(), "x=y".to_string())
            ]
        );
    }
}
