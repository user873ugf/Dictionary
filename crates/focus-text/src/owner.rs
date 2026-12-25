//! De qual programa é um campo ou uma janela, por todos os nomes que ele tem:
//! é o que decide se o programa pode ser lido.

use std::path::Path;

use hypr::Window;

/// Programas que só hospedam outros: o nome deles não diz qual é o app.
const HOSTS: &[&str] = &[
    "electron",
    "python",
    "java",
    "node",
    "webkitwebprocess",
    "bwrap",
    "xdg-dbus-proxy",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owner {
    pub pid: u32,
    /// Nome para mostrar e para a lista de excluídos ("obsidian").
    pub process: String,
    /// Todos os nomes conhecidos, para comparar com a lista de excluídos.
    pub names: Vec<String>,
}

impl Owner {
    /// `label`: o nome que o programa informa à acessibilidade. `window`: a
    /// janela dele, se for conhecida.
    pub fn new(pid: u32, label: &str, window: Option<&Window>) -> Owner {
        let pid = app_pid(pid);
        let mut names = process_names(pid);
        if let Some(w) = window {
            names.extend([w.class.clone(), w.initial_class.clone()]);
        }
        names.push(label.to_string());
        names.retain(|n| !n.trim().is_empty());
        let process = names
            .iter()
            .find(|n| !is_host(n))
            .or(names.first())
            .cloned()
            .unwrap_or_default();
        Owner {
            pid,
            process,
            names,
        }
    }
}

fn is_host(name: &str) -> bool {
    let name = name.to_lowercase();
    HOSTS.iter().any(|h| {
        name.strip_prefix(h)
            .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit() || c == '.'))
    })
}

fn read(pid: u32, file: &str) -> Option<String> {
    std::fs::read_to_string(format!("/proc/{pid}/{file}")).ok()
}

/// O WebKit desenha cada página num processo à parte: vale o app que o abriu.
fn app_pid(pid: u32) -> u32 {
    let comm = read(pid, "comm").unwrap_or_default();
    if comm.trim_start().starts_with("WebKit") {
        parent(pid).unwrap_or(pid)
    } else {
        pid
    }
}

fn parent(pid: u32) -> Option<u32> {
    // O nome entre parênteses pode ter espaços e parênteses.
    let stat = read(pid, "stat")?;
    let after = &stat[stat.rfind(')')? + 1..];
    after.split_whitespace().nth(1)?.parse().ok()
}

/// `a` abriu `b`, ou são o mesmo processo.
pub fn is_ancestor(a: u32, b: u32) -> bool {
    let mut current = b;
    for _ in 0..12 {
        if current == a {
            return true;
        }
        match parent(current) {
            Some(p) if p > 1 => current = p,
            _ => return false,
        }
    }
    false
}

fn process_names(pid: u32) -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(exe) = std::fs::read_link(format!("/proc/{pid}/exe")) {
        let exe = exe.to_string_lossy().into_owned();
        names.extend(base_name(exe.trim_end_matches(" (deleted)")));
    }
    let arguments = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    let arguments: Vec<String> = arguments
        .split(|b| *b == 0)
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect();
    if names.first().is_none_or(|n| is_host(n)) {
        names.extend(script_name(&arguments));
    }
    names.extend(read(pid, "comm").map(|c| c.trim().to_string()));
    names
}

/// O app que um Electron ou um Python está rodando, pela linha de comando:
/// `/usr/lib/electron39/electron /usr/lib/bitwarden/app.asar` é "bitwarden".
fn script_name(arguments: &[String]) -> Option<String> {
    let script = arguments
        .iter()
        .skip(1)
        .find(|a| !a.starts_with('-') && a.contains('/'))?;
    let path = Path::new(script);
    let generic = |name: &str| {
        matches!(
            name,
            "app.asar" | "app" | "resources" | "dist" | "main.js" | "index.js" | "__main__.py"
        )
    };
    path.ancestors()
        .filter_map(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .find(|n| !generic(n))
}

fn base_name(path: &str) -> Option<String> {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(line: &str) -> Vec<String> {
        line.split(' ').map(String::from).collect()
    }

    #[test]
    fn electron_and_python_apps_are_named_by_their_script() {
        for (line, name) in [
            (
                "/usr/lib/electron39/electron /usr/lib/bitwarden/app.asar",
                "bitwarden",
            ),
            (
                "electron --enable-wayland-ime /usr/lib/obsidian/app.asar",
                "obsidian",
            ),
            ("/usr/bin/python /usr/bin/anki", "anki"),
        ] {
            assert_eq!(script_name(&arguments(line)).as_deref(), Some(name));
        }
        assert_eq!(script_name(&arguments("python -m http.server")), None);
    }

    #[test]
    fn hosts_are_not_the_app() {
        for host in ["electron", "electron39", "python3.14", "WebKitWebProcess"] {
            assert!(is_host(host), "{host}");
        }
        for app in ["obsidian", "electronmail", "javafx-notes"] {
            assert!(!is_host(app), "{app}");
        }
    }

    #[test]
    fn this_process_has_a_name_and_a_parent() {
        let me = std::process::id();
        let owner = Owner::new(me, "Teste", None);
        assert!(!owner.process.is_empty());
        assert!(owner.names.contains(&"Teste".to_string()));
        let parent = parent(me).unwrap();
        assert!(is_ancestor(parent, me));
        assert!(!is_ancestor(me, parent));
    }
}
