//! Conversa com o Hyprland pelos dois sockets dele, que só o usuário da sessão
//! consegue abrir:
//!
//! - `.socket.sock`: um pedido por conexão, o mesmo que o `hyprctl` faz;
//! - `.socket2.sock`: eventos, um por linha (`nome>>dados`).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;

/// Ele responde em menos de um milissegundo, menos com o computador sufocado.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// Uma sessão do Hyprland em execução.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hyprland {
    dir: PathBuf,
}

/// Janela, como o Hyprland a informa. Posição e tamanho em pixels lógicos.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Window {
    /// "0x55d0…": identifica a janela enquanto ela existe.
    pub address: String,
    pub at: [i32; 2],
    pub size: [i32; 2],
    pub class: String,
    pub initial_class: String,
    pub pid: i64,
    pub monitor: i64,
}

/// Monitor, com a posição em pixels lógicos e o tamanho em pixels reais.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Monitor {
    pub id: i64,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f64,
    /// Rotação: de 1 em 1, um quarto de volta (os ímpares trocam os lados).
    pub transform: i32,
    /// Espaço das barras: esquerda, cima, direita, baixo.
    pub reserved: [i32; 4],
}

impl Monitor {
    /// Tamanho em pixels lógicos.
    pub fn logical_size(&self) -> (i32, i32) {
        let scale = if self.scale > 0.0 { self.scale } else { 1.0 };
        let size = |n: i32| (f64::from(n) / scale).round() as i32;
        if self.transform % 2 == 1 {
            (size(self.height), size(self.width))
        } else {
            (size(self.width), size(self.height))
        }
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        let (w, h) = self.logical_size();
        x >= self.x && y >= self.y && x < self.x + w && y < self.y + h
    }
}

/// Atalho já registrado no Hyprland.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Bind {
    pub modmask: u32,
    pub key: String,
    /// Tecla pela posição (`code:59`), ou zero.
    pub keycode: u32,
    pub submap: String,
    pub description: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Version {
    pub version: String,
    pub commit: String,
    #[serde(rename = "abiHash")]
    pub abi_hash: String,
}

/// Pasta dos sockets de todas as sessões do usuário.
fn runtime_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("hypr"))
}

impl Hyprland {
    /// A sessão em que este processo roda. `None` fora do Hyprland.
    pub fn current() -> Option<Hyprland> {
        let signature = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
        Hyprland::at(&runtime_dir()?.join(signature))
    }

    /// Qualquer sessão aberta, para quem começou antes dela (o início
    /// automático).
    pub fn find() -> Option<Hyprland> {
        std::fs::read_dir(runtime_dir()?)
            .ok()?
            .flatten()
            .find_map(|e| Hyprland::at(&e.path()))
    }

    /// Só vale se alguém atende no socket: uma sessão que caiu deixa a pasta.
    fn at(dir: &Path) -> Option<Hyprland> {
        UnixStream::connect(dir.join(".socket.sock")).ok()?;
        Some(Hyprland {
            dir: dir.to_path_buf(),
        })
    }

    /// Nome da sessão (`HYPRLAND_INSTANCE_SIGNATURE`).
    pub fn signature(&self) -> String {
        self.dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Processo do Hyprland e nome do socket do Wayland, do arquivo que ele
    /// deixa na pasta da sessão.
    pub fn lock(&self) -> Option<(u32, String)> {
        parse_lock(&std::fs::read_to_string(self.dir.join("hyprland.lock")).ok()?)
    }

    pub fn request(&self, command: &str) -> Result<String, String> {
        self.request_for(command, REQUEST_TIMEOUT)
    }

    pub fn request_for(&self, command: &str, timeout: Duration) -> Result<String, String> {
        let send = || -> std::io::Result<String> {
            let mut socket = UnixStream::connect(self.dir.join(".socket.sock"))?;
            socket.set_read_timeout(Some(timeout))?;
            socket.set_write_timeout(Some(timeout))?;
            socket.write_all(command.as_bytes())?;
            let mut answer = Vec::new();
            socket.read_to_end(&mut answer)?;
            Ok(String::from_utf8_lossy(&answer).into_owned())
        };
        send().map_err(|e| format!("o Hyprland não respondeu: {e}"))
    }

    fn json<T: DeserializeOwned>(&self, command: &str) -> Result<T, String> {
        let answer = self.request(&format!("j/{command}"))?;
        serde_json::from_str(&answer)
            .map_err(|e| format!("resposta inesperada do Hyprland a {command}: {e}"))
    }

    /// Roda código Lua na configuração em uso (some quando ela é recarregada).
    pub fn eval(&self, lua: &str) -> Result<(), String> {
        match self.request(&format!("eval {lua}"))?.trim() {
            "ok" => Ok(()),
            error => Err(error.to_string()),
        }
    }

    /// Janela ativa. `None` na área de trabalho vazia.
    pub fn active_window(&self) -> Result<Option<Window>, String> {
        let w: Window = self.json("activewindow")?;
        Ok((!w.address.is_empty()).then_some(w))
    }

    pub fn windows(&self) -> Result<Vec<Window>, String> {
        self.json("clients")
    }

    pub fn monitors(&self) -> Result<Vec<Monitor>, String> {
        self.json("monitors")
    }

    pub fn binds(&self) -> Result<Vec<Bind>, String> {
        self.json("binds")
    }

    pub fn version(&self) -> Result<Version, String> {
        self.json("version")
    }

    /// Posição do mouse, em pixels lógicos.
    pub fn cursor(&self) -> Result<(i32, i32), String> {
        #[derive(Deserialize)]
        struct Position {
            x: i32,
            y: i32,
        }
        self.json::<Position>("cursorpos").map(|p| (p.x, p.y))
    }

    /// Começa a ouvir os eventos.
    pub fn events(&self) -> std::io::Result<Events> {
        let socket = UnixStream::connect(self.dir.join(".socket2.sock"))?;
        Ok(Events(BufReader::new(socket)))
    }
}

/// Eventos do Hyprland, um por vez. Acaba quando a sessão fecha ou quando o
/// [`Stop`] é usado.
pub struct Events(BufReader<UnixStream>);

/// Encerra um [`Events`] que está esperando em outra thread.
pub struct Stop(UnixStream);

impl Stop {
    pub fn stop(&self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

impl Events {
    pub fn stopper(&self) -> std::io::Result<Stop> {
        self.0.get_ref().try_clone().map(Stop)
    }
}

impl Iterator for Events {
    type Item = (String, String);

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let mut line = Vec::new();
            if self.0.read_until(b'\n', &mut line).ok()? == 0 {
                return None;
            }
            if let Some(event) = parse_event(&String::from_utf8_lossy(&line)) {
                return Some(event);
            }
        }
    }
}

fn parse_event(line: &str) -> Option<(String, String)> {
    let (name, data) = line.trim_end_matches('\n').split_once(">>")?;
    Some((name.to_string(), data.to_string()))
}

fn parse_lock(text: &str) -> Option<(u32, String)> {
    let mut lines = text.lines();
    let pid = lines.next()?.trim().parse().ok()?;
    Some((pid, lines.next()?.trim().to_string()))
}

/// Texto entre aspas para um código Lua.
pub fn lua_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\0' => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_and_empty_desktop() {
        let json = r#"{"address":"0x5a","mapped":true,"at":[22,60],"size":[800,600],
            "class":"brave-browser","initialClass":"brave-browser","pid":4242,"monitor":0}"#;
        let w: Window = serde_json::from_str(json).unwrap();
        assert_eq!((w.at, w.size, w.pid), ([22, 60], [800, 600], 4242));
        let empty: Window = serde_json::from_str("{}").unwrap();
        assert!(empty.address.is_empty());
    }

    #[test]
    fn monitor_logical_size_follows_scale_and_rotation() {
        let mut m = Monitor {
            x: 100,
            width: 2560,
            height: 1440,
            scale: 1.6,
            ..Default::default()
        };
        assert_eq!(m.logical_size(), (1600, 900));
        assert!(m.contains(1699, 899) && !m.contains(1700, 0) && !m.contains(99, 0));
        m.transform = 1;
        assert_eq!(m.logical_size(), (900, 1600));
    }

    #[test]
    fn events_split_on_the_first_separator() {
        assert_eq!(
            parse_event("custom>>dicionario>>traduzir\n"),
            Some(("custom".into(), "dicionario>>traduzir".into()))
        );
        assert_eq!(parse_event("lixo\n"), None);
    }

    #[test]
    fn lock_file() {
        assert_eq!(
            parse_lock("812\nwayland-1\n"),
            Some((812, "wayland-1".into()))
        );
        assert_eq!(parse_lock(""), None);
    }

    #[test]
    fn lua_strings_are_escaped() {
        assert_eq!(lua_string(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(lua_string("a\nb"), r#""a\nb""#);
    }
}
