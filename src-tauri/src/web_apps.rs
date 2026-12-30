//! Programas feitos em Chromium (Brave, Discord, Obsidian, Claude): eles só
//! informam o texto se abrem com `--force-renderer-accessibility`. Aqui a opção
//! entra nos atalhos do menu deles, quando o usuário pede.
//!
//! O atalho do sistema não muda: o app põe uma cópia, com a opção, em
//! `~/.local/share/applications`, que tem prioridade. Um atalho que já é do
//! usuário recebe só a opção. Desligar desfaz as duas coisas.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager};

const FLAG: &str = "--force-renderer-accessibility";
/// Linha das cópias feitas pelo app.
const MARK: &str = "X-Dicionario-Copia=true";
/// Arquivo que diz que a opção está ligada, na pasta de configuração do app.
const ENABLED_FILE: &str = "programas-web";
/// Arquivo que todo programa com o Chromium leva junto.
const CHROMIUM_FILE: &str = "chrome_100_percent.pak";
/// Um script de abertura é pequeno; acima disso é um programa.
const MAX_SCRIPT: u64 = 256 * 1024;

/// Programas web conhecidos, para quando o script de abertura deles não diz o
/// caminho do Electron às claras.
const KNOWN: &[&str] = &[
    "brave",
    "chromium",
    "claude",
    "code",
    "discord",
    "microsoft-edge",
    "notion",
    "obsidian",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WebApps {
    pub enabled: bool,
    /// Nomes dos programas encontrados.
    pub apps: Vec<String>,
}

/// Onde ficam os atalhos e os programas.
struct Places {
    /// `~/.local/share/applications`.
    user: PathBuf,
    /// As pastas do sistema, da prioridade maior para a menor.
    system: Vec<PathBuf>,
    /// Pastas do `PATH`.
    programs: Vec<PathBuf>,
}

impl Places {
    fn current() -> Option<Places> {
        let absolute = |name| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let data = absolute("XDG_DATA_HOME")
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))?;
        let list = std::env::var_os("XDG_DATA_DIRS")
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        let path = std::env::var_os("PATH").unwrap_or_else(|| "/usr/local/bin:/usr/bin".into());
        Some(Places {
            user: data.join("applications"),
            system: std::env::split_paths(&list)
                .map(|d| d.join("applications"))
                .collect(),
            programs: std::env::split_paths(&path).collect(),
        })
    }
}

/// Um atalho de um programa feito em Chromium.
struct Entry {
    name: String,
    /// Atalho do usuário, onde a opção vai.
    target: PathBuf,
    /// Conteúdo sem a opção.
    original: String,
    /// O atalho é do sistema, e o do usuário é (ou vai ser) uma cópia.
    copy: bool,
}

#[tauri::command(async)]
pub fn web_apps_status(app: AppHandle) -> Result<WebApps, String> {
    let entries = entries(&places()?, &excluded(&app));
    Ok(summary(&entries, enabled_file(&app)?.exists()))
}

/// Liga ou desliga a opção em todos. Vale quando cada programa abrir de novo.
#[tauri::command(async)]
pub fn web_apps_set(app: AppHandle, enabled: bool) -> Result<WebApps, String> {
    // Ao desligar, vale também para um programa excluído depois de ligar.
    let excluded = if enabled { excluded(&app) } else { vec![] };
    let entries = entries(&places()?, &excluded);
    let file = enabled_file(&app)?;
    let done = apply(&entries, enabled).and_then(|()| {
        if enabled {
            std::fs::write(&file, "")
        } else if file.exists() {
            std::fs::remove_file(&file)
        } else {
            Ok(())
        }
    });
    done.map_err(|e| format!("Não consegui mudar os atalhos: {e}"))?;
    Ok(summary(&entries, enabled))
}

/// Ao abrir o app: um programa instalado ou atualizado depois também recebe a
/// opção.
pub fn refresh(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        if !enabled_file(&app).is_ok_and(|f| f.exists()) {
            return;
        }
        let Some(places) = Places::current() else {
            return;
        };
        if let Err(e) = apply(&entries(&places, &excluded(&app)), true) {
            eprintln!("programas web: {e}");
        }
    });
}

fn places() -> Result<Places, String> {
    Places::current().ok_or_else(|| "Não achei a sua pasta pessoal.".into())
}

fn enabled_file(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    Ok(dir.join(ENABLED_FILE))
}

fn excluded(app: &AppHandle) -> Vec<String> {
    let settings = app.state::<crate::SettingsState>();
    let settings = settings.current.lock().unwrap();
    settings.monitor.excluded_apps.clone()
}

fn summary(entries: &[Entry], enabled: bool) -> WebApps {
    let mut apps: Vec<String> = entries.iter().map(|e| e.name.clone()).collect();
    apps.sort_by_key(|n| n.to_lowercase());
    apps.dedup();
    WebApps { enabled, apps }
}

/// Os atalhos dos programas feitos em Chromium, menos os excluídos.
fn entries(places: &Places, excluded: &[String]) -> Vec<Entry> {
    // Nome do arquivo → atalho do sistema que vale.
    let mut system: BTreeMap<String, String> = BTreeMap::new();
    for dir in &places.system {
        for (id, text) in desktop_files(dir) {
            system.entry(id).or_insert(text);
        }
    }
    let mut found = Vec::new();
    for (id, text) in desktop_files(&places.user) {
        if !text.lines().any(|l| l == MARK) {
            system.remove(&id);
            found.push((id, text, false));
        } else if !system.contains_key(&id) {
            // O programa foi desinstalado, e a cópia ficou.
            let _ = std::fs::remove_file(places.user.join(&id));
        }
    }
    found.extend(system.into_iter().map(|(id, text)| (id, text, true)));

    let entry = |(id, text, copy): (String, String, bool)| {
        let command = value(&text, "Exec")?;
        let program = words(command)
            .into_iter()
            .map(|(_, _, word)| word)
            .find(|w| !is_environment(w))?;
        let name = value(&text, "Name").unwrap_or(&id).to_string();
        let stem = Path::new(&program)
            .file_name()?
            .to_string_lossy()
            .to_string();
        let names = [stem, name.clone(), id.trim_end_matches(".desktop").into()];
        if value(&text, "Hidden") == Some("true")
            || focus_text::is_excluded_owner(&names, excluded)
            || !uses_chromium(&program, &places.programs)
        {
            return None;
        }
        Some(Entry {
            name,
            target: places.user.join(&id),
            original: without_flag(&text),
            copy,
        })
    };
    found.into_iter().filter_map(entry).collect()
}

fn desktop_files(dir: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let name = f.file_name().into_string().ok()?;
            let text = name
                .ends_with(".desktop")
                .then(|| std::fs::read_to_string(f.path()).ok())??;
            Some((name, text))
        })
        .collect();
    out.sort();
    out
}

/// Liga ou desliga a opção em cada atalho.
fn apply(entries: &[Entry], enabled: bool) -> io::Result<()> {
    for entry in entries {
        let text = match (enabled, entry.copy) {
            (false, true) => {
                if entry.target.exists() {
                    std::fs::remove_file(&entry.target)?;
                }
                continue;
            }
            (false, false) => entry.original.clone(),
            (true, copy) => with_flag(&entry.original, copy),
        };
        if std::fs::read_to_string(&entry.target).is_ok_and(|now| now == text) {
            continue;
        }
        if let Some(dir) = entry.target.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&entry.target, text)?;
    }
    Ok(())
}

/// Valor de uma chave no grupo principal do atalho.
fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .skip_while(|l| l.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix('='))
        .map(str::trim)
}

fn with_flag(text: &str, copy: bool) -> String {
    let mut out = String::new();
    for line in text.lines() {
        match line.strip_prefix("Exec=") {
            Some(command) => out.push_str(&format!("Exec={}", command_with_flag(command))),
            // Senão o menu abre o programa pelo D-Bus e ignora o comando.
            None if copy && line == "DBusActivatable=true" => {
                out.push_str("DBusActivatable=false");
            }
            None => out.push_str(line),
        }
        out.push('\n');
        if copy && line.trim() == "[Desktop Entry]" {
            out.push_str(MARK);
            out.push('\n');
        }
    }
    out
}

fn without_flag(text: &str) -> String {
    let flag = format!(" {FLAG}");
    text.split_inclusive('\n')
        .map(|line| match line.starts_with("Exec=") {
            true => line.replacen(&flag, "", 1),
            false => line.to_string(),
        })
        .collect()
}

/// Põe a opção logo depois do programa.
fn command_with_flag(command: &str) -> String {
    let end = words(command)
        .into_iter()
        .find(|(_, _, word)| !is_environment(word))
        .map(|(_, end, _)| end);
    match end {
        Some(end) => format!("{} {FLAG}{}", &command[..end], &command[end..]),
        None => command.to_string(),
    }
}

/// `env` ou `NOME=valor`, antes do programa.
fn is_environment(word: &str) -> bool {
    let assignment = word
        .split_once('=')
        .is_some_and(|(name, _)| !name.is_empty() && !name.contains(['/', '-']));
    assignment || word == "env" || word == "/usr/bin/env"
}

/// Palavras de um comando: começo, fim e o texto sem as aspas.
fn words(command: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut current: Option<(usize, String)> = None;
    let mut quoted = false;
    let mut escaped = false;
    for (i, c) in command.char_indices() {
        if c == ' ' && !quoted {
            if let Some((start, word)) = current.take() {
                out.push((start, i, word));
            }
            continue;
        }
        let (_, word) = current.get_or_insert((i, String::new()));
        match c {
            _ if escaped => {
                word.push(c);
                escaped = false;
            }
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            _ => word.push(c),
        }
    }
    if let Some((start, word)) = current {
        out.push((start, command.len(), word));
    }
    out
}

/// O programa é o Chromium, um Electron ou um script que abre um deles.
fn uses_chromium(program: &str, path: &[PathBuf]) -> bool {
    let find = |program: &str| {
        if program.starts_with('/') {
            return Path::new(program).canonicalize().ok();
        }
        path.iter()
            .find_map(|d| d.join(program).canonicalize().ok())
    };
    let beside = |file: &Path| {
        file.parent()
            .is_some_and(|dir| dir.join(CHROMIUM_FILE).exists())
    };
    let Some(file) = find(program) else {
        return false;
    };
    if beside(&file) {
        return true;
    }
    let small = file.metadata().is_ok_and(|m| m.len() <= MAX_SCRIPT);
    let Some(script) = small
        .then(|| std::fs::read_to_string(&file).ok())
        .flatten()
        .filter(|s| s.starts_with("#!"))
    else {
        return false;
    };
    let name = Path::new(program).file_name().unwrap_or_default();
    let name = name.to_string_lossy().to_lowercase();
    let known = |k: &str| {
        name.strip_prefix(k)
            .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
    };
    if KNOWN.iter().any(|k| known(k)) {
        return true;
    }
    script
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .flat_map(|l| l.split(|c: char| c.is_whitespace() || "\"'=;(){}$".contains(c)))
        .filter(|word| !word.is_empty())
        .any(|word| {
            let name = word.rsplit('/').next().unwrap_or(word);
            let version = name.strip_prefix("electron");
            version.is_some_and(|v| v.chars().all(|c| c.is_ascii_digit()))
                || (word.starts_with('/') && find(word).is_some_and(|f| beside(&f)))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISCORD: &str = "[Desktop Entry]\nName=Discord\nExec=/opt/discord/Discord %U\n\
                           DBusActivatable=true\n\n[Desktop Action new]\nName=Outro\n\
                           Exec=env A=1 \"/opt/discord/Discord\" --new\n";

    #[test]
    fn the_option_goes_after_the_program() {
        let changed = with_flag(DISCORD, true);
        assert_eq!(
            changed,
            format!(
                "[Desktop Entry]\n{MARK}\nName=Discord\nExec=/opt/discord/Discord {FLAG} %U\n\
                 DBusActivatable=false\n\n[Desktop Action new]\nName=Outro\n\
                 Exec=env A=1 \"/opt/discord/Discord\" {FLAG} --new\n"
            )
        );
        assert_eq!(without_flag(&with_flag(DISCORD, false)), DISCORD);
        assert_eq!(value(DISCORD, "Name"), Some("Discord"));
    }

    #[test]
    fn finds_changes_and_restores_the_web_apps() {
        let root = std::env::temp_dir().join(format!("dicionario-web-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let write = |path: &str, text: &str| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let r = root.display();
        let desktop =
            |name: &str, exec: &str| format!("[Desktop Entry]\nName={name}\nExec={exec}\n");
        write("opt/app/chrome_100_percent.pak", "");
        write("opt/app/app", "binário");
        write(
            "bin/app",
            &format!("#!/bin/sh\nexec {r}/opt/app/app \"$@\"\n"),
        );
        write(
            "bin/notas",
            "#!/bin/sh\nexec electron39 /usr/lib/notas.asar \"$@\"\n",
        );
        write(
            "bin/bitwarden-desktop",
            "#!/bin/sh\nexec electron39 /x \"$@\"\n",
        );
        write(
            "bin/claude-desktop",
            "#!/bin/sh\n. ./comum.sh\nabrir \"$@\"\n",
        );
        write(
            "sys/claude.desktop",
            &desktop("Claude", "claude-desktop %u"),
        );
        write("bin/editor", "#!/bin/sh\n# electron\nexec /usr/bin/vim\n");
        write("sys/app.desktop", &desktop("App", "app %U"));
        write(
            "sys/bitwarden.desktop",
            &desktop("Bitwarden", "bitwarden-desktop"),
        );
        write("sys/editor.desktop", &desktop("Editor", "editor"));
        write("user/notas.desktop", &desktop("Notas", "notas"));
        let places = Places {
            user: root.join("user"),
            system: vec![root.join("sys")],
            programs: vec![root.join("bin")],
        };
        let excluded = ["bitwarden".to_string()];
        let read = |path: &str| std::fs::read_to_string(root.join(path));

        let found = entries(&places, &excluded);
        assert_eq!(summary(&found, true).apps, ["App", "Claude", "Notas"]);
        apply(&found, true).unwrap();
        assert!(
            read("user/app.desktop")
                .unwrap()
                .contains(&format!("app {FLAG} %U"))
        );
        assert!(
            read("user/notas.desktop")
                .unwrap()
                .contains(&format!("notas {FLAG}\n"))
        );
        assert!(read("user/bitwarden.desktop").is_err());

        // De novo não repete a opção, e um atalho atualizado passa para a cópia.
        write("sys/app.desktop", &desktop("App 2", "app --novo %U"));
        apply(&entries(&places, &excluded), true).unwrap();
        let copy = read("user/app.desktop").unwrap();
        assert!(copy.contains(&format!("Name=App 2\nExec=app {FLAG} --novo %U")));

        apply(&entries(&places, &excluded), false).unwrap();
        assert!(read("user/app.desktop").is_err());
        assert_eq!(
            read("user/notas.desktop").unwrap(),
            desktop("Notas", "notas")
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
