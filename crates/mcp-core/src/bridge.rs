//! A ponte entre o cliente MCP e o app.
//!
//! - O app, com o MCP ligado, abre um [`Listener`] em `127.0.0.1` numa porta
//!   livre e grava a porta e uma chave aleatória no [arquivo de
//!   conexão](CONNECTION_FILE), na pasta de dados do app.
//! - O cliente (Claude Desktop) abre `dicionario.exe --mcp`, que roda
//!   [`run_proxy`]: lê o arquivo, conecta, manda a chave na primeira linha e
//!   depois só copia as linhas do stdin para o app e as respostas para o
//!   stdout. Se o app estiver fechado, abre-o na bandeja e espera.
//! - Se o app não abrir ou o MCP estiver desligado, a ponte responde ela
//!   mesma, com uma única ferramenta que explica o problema ao modelo.
//!
//! Só aceita conexões de `127.0.0.1`, e só com a chave, que muda a cada vez
//! que o app abre; outros usuários do PC não leem a pasta de dados.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Access;
use crate::catalog::Tool;
use crate::protocol::{Handler, Server, ToolOutput};

/// Nome do arquivo de conexão, na pasta de dados do app.
pub const CONNECTION_FILE: &str = "mcp.json";

/// Quanto a ponte espera o app abrir (com o disco frio, carregar o
/// WebView e os dicionários pode levar uns segundos).
pub const LAUNCH_TIMEOUT: Duration = Duration::from_secs(45);

/// Linhas maiores que isso fecham a conexão (texto para corrigir ou
/// traduzir cabe com folga).
const MAX_LINE: usize = 8 * 1024 * 1024;

/// O que o app grava no arquivo de conexão.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionInfo {
    /// Processo do app.
    pub pid: u32,
    pub access: Access,
    /// Porta em `127.0.0.1`; `None` com o MCP desligado.
    pub port: Option<u16>,
    pub token: Option<String>,
    /// Quando o arquivo foi gravado (ms desde 1970).
    pub updated_at: u64,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// A pasta de dados do app sem o Tauri, igual ao `app_data_dir()` dele:
/// `%APPDATA%\<id>` no Windows, `~/Library/Application Support/<id>` no
/// macOS e `$XDG_DATA_HOME/<id>` (ou `~/.local/share/<id>`) no Linux.
pub fn app_data_dir(identifier: &str) -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    }?;
    Some(base.join(identifier))
}

pub fn read_info(path: &Path) -> Option<ConnectionInfo> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// Grava o arquivo (num temporário e renomeia, para a ponte nunca ler pela metade).
pub fn write_info(path: &Path, info: &ConnectionInfo) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(
        &tmp,
        serde_json::to_string_pretty(info).map_err(io::Error::other)?,
    )?;
    fs::rename(&tmp, path)
}

/// 32 bytes aleatórios em hexadecimal.
pub fn new_token() -> io::Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Compara sem parar no primeiro byte diferente.
fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

#[derive(Serialize, Deserialize)]
struct Hello {
    token: String,
}

/// Lê uma linha com limite de tamanho. `None` no fim da conexão.
fn read_line(reader: &mut impl BufRead, buf: &mut Vec<u8>) -> io::Result<Option<String>> {
    buf.clear();
    let n = reader.take(MAX_LINE as u64 + 1).read_until(b'\n', buf)?;
    if n == 0 {
        return Ok(None);
    }
    if buf.len() > MAX_LINE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "mensagem grande demais",
        ));
    }
    Ok(Some(String::from_utf8_lossy(buf).into_owned()))
}

/// O servidor TCP do app. Cada conexão roda numa thread.
pub struct Listener {
    port: u16,
    token: String,
    stop: Arc<AtomicBool>,
}

impl Listener {
    /// Abre numa porta livre de `127.0.0.1`.
    pub fn start<H: Handler + 'static>(server: Arc<Server<H>>) -> io::Result<Listener> {
        let socket = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
        let port = socket.local_addr()?.port();
        let token = new_token()?;
        let stop = Arc::new(AtomicBool::new(false));
        {
            let token = token.clone();
            let stop = stop.clone();
            thread::Builder::new()
                .name("mcp-listener".into())
                .spawn(move || {
                    for stream in socket.incoming() {
                        if stop.load(Ordering::SeqCst) {
                            break;
                        }
                        let Ok(stream) = stream else { continue };
                        let server = server.clone();
                        let token = token.clone();
                        let stop = stop.clone();
                        let _ =
                            thread::Builder::new()
                                .name("mcp-connection".into())
                                .spawn(move || {
                                    if let Err(e) = serve(&server, stream, &token, &stop) {
                                        eprintln!("mcp: conexão: {e}");
                                    }
                                });
                    }
                })?;
        }
        Ok(Listener { port, token, stop })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    /// Para de aceitar conexões; as abertas fecham no próximo pedido.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        // Acorda o `accept`.
        let _ = TcpStream::connect_timeout(
            &SocketAddr::from((Ipv4Addr::LOCALHOST, self.port)),
            Duration::from_millis(200),
        );
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Atende uma conexão: primeiro a chave, depois uma mensagem por linha.
fn serve<H: Handler>(
    server: &Server<H>,
    stream: TcpStream,
    token: &str,
    stop: &AtomicBool,
) -> io::Result<()> {
    if !stream.peer_addr()?.ip().is_loopback() {
        return Ok(());
    }
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = stream;
    let mut buf = Vec::new();
    let hello =
        read_line(&mut reader, &mut buf)?.and_then(|l| serde_json::from_str::<Hello>(&l).ok());
    if !hello.is_some_and(|h| same_token(&h.token, token)) {
        writeln!(writer, "{}", json!({"ok": false}))?;
        return Ok(());
    }
    writeln!(writer, "{}", json!({"ok": true}))?;
    writer.flush()?;
    reader.get_ref().set_read_timeout(None)?;

    let mut session = server.session();
    while let Some(line) = read_line(&mut reader, &mut buf)? {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        if let Some(response) = session.handle_line(&line) {
            writer.write_all(response.as_bytes())?;
            writer.write_all(b"\n")?;
            writer.flush()?;
        }
    }
    Ok(())
}

/// Conecta ao app e passa pela chave.
pub fn connect(info: &ConnectionInfo) -> io::Result<TcpStream> {
    let (Some(port), Some(token)) = (info.port, info.token.as_deref()) else {
        return Err(io::Error::new(io::ErrorKind::NotConnected, "MCP desligado"));
    };
    let stream = TcpStream::connect_timeout(
        &SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
        Duration::from_secs(2),
    )?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut writer = stream.try_clone()?;
    writeln!(
        writer,
        "{}",
        serde_json::to_string(&Hello {
            token: token.to_string()
        })
        .map_err(io::Error::other)?
    )?;
    writer.flush()?;
    let mut reader = BufReader::new(&stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let ok = serde_json::from_str::<Value>(&line)
        .ok()
        .and_then(|v| v.get("ok").and_then(Value::as_bool))
        .unwrap_or(false);
    if !ok {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "chave recusada",
        ));
    }
    stream.set_read_timeout(None)?;
    Ok(stream)
}

/// Por que a ponte não chegou ao app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unavailable {
    /// O app está aberto com o MCP desligado.
    Off,
    /// O app não abriu (ou não respondeu) a tempo.
    NotRunning(String),
}

impl Unavailable {
    pub fn message(&self) -> String {
        match self {
            Unavailable::Off => "O app Dicionário está aberto, mas o MCP está desligado. \
                Peça ao usuário para abrir o Dicionário (ícone na bandeja) > Configurações > \
                Claude e assistentes (MCP), escolher \"somente leitura\" ou \"leitura e escrita\" \
                e depois reiniciar o Claude Desktop (ou reconectar o servidor)."
                .to_string(),
            Unavailable::NotRunning(detail) => format!(
                "Não consegui falar com o app Dicionário ({detail}). Peça ao usuário para abrir \
                 o Dicionário, conferir em Configurações > Claude e assistentes (MCP) que o MCP \
                 está ligado e depois reconectar o servidor."
            ),
        }
    }
}

/// O servidor que a ponte usa quando o app não está disponível: só a
/// ferramenta de estado, com a explicação.
pub struct Fallback(pub Unavailable);

impl Handler for Fallback {
    fn access(&self) -> Access {
        Access::ReadOnly
    }

    fn call(&self, _tool: &str, _args: Map<String, Value>) -> Result<ToolOutput, String> {
        Err(self.0.message())
    }
}

pub fn fallback_server(version: &str, why: Unavailable) -> Server<Fallback> {
    let mut server = Server::new(version, Fallback(why));
    let status: Vec<Tool> = server
        .tools
        .drain(..)
        .filter(|t| t.name == "estado_do_app")
        .collect();
    server.tools = status;
    server.instructions = format!("{} {}", server.instructions, server.handler.0.message());
    server
}

/// Acha o app ou o abre. `launch` abre o app (na bandeja); `info_path` é o
/// arquivo de conexão.
pub fn reach_app(
    info_path: &Path,
    launch: &dyn Fn() -> io::Result<()>,
    timeout: Duration,
) -> Result<TcpStream, Unavailable> {
    if let Some(info) = read_info(info_path)
        && let Ok(stream) = connect(&info)
    {
        return Ok(stream);
    }
    // Fechado, desligado ou o arquivo ficou de uma sessão que caiu: abrir o
    // app não faz mal (se já estiver aberto, ele não mostra a janela).
    if let Err(e) = launch() {
        return Err(Unavailable::NotRunning(format!("não abriu: {e}")));
    }
    let start = Instant::now();
    let launched_at = now_ms();
    let mut last_err = String::from("o app não respondeu");
    while start.elapsed() < timeout {
        if let Some(info) = read_info(info_path) {
            match connect(&info) {
                Ok(stream) => return Ok(stream),
                Err(e) => last_err = e.to_string(),
            }
            // App aberto e desligado: o arquivo foi gravado agora, ou já
            // era dele e o processo segue de pé (passados uns segundos).
            if info.access == Access::Off
                && (info.updated_at + 1_000 >= launched_at
                    || start.elapsed() > Duration::from_secs(5))
            {
                return Err(Unavailable::Off);
            }
        }
        thread::sleep(Duration::from_millis(250));
    }
    Err(Unavailable::NotRunning(last_err))
}

/// Copia as linhas entre o stdio e o app até um dos lados fechar.
pub fn pipe(
    stream: TcpStream,
    input: impl Read + Send + 'static,
    mut output: impl Write,
) -> io::Result<()> {
    let mut to_app = stream.try_clone()?;
    thread::spawn(move || {
        let mut input = BufReader::new(input);
        let mut buf = Vec::new();
        while let Ok(Some(line)) = read_line(&mut input, &mut buf) {
            let mut bytes = line.into_bytes();
            if !bytes.ends_with(b"\n") {
                bytes.push(b'\n');
            }
            if to_app
                .write_all(&bytes)
                .and_then(|_| to_app.flush())
                .is_err()
            {
                break;
            }
        }
        // Cliente fechou: avisa o app, que responde o que falta e fecha a
        // conexão; aí a leitura abaixo termina.
        let _ = to_app.shutdown(std::net::Shutdown::Write);
    });
    let mut from_app = BufReader::new(stream);
    let mut buf = Vec::new();
    while let Some(line) = read_line(&mut from_app, &mut buf)? {
        output.write_all(line.as_bytes())?;
        output.flush()?;
    }
    Ok(())
}

/// Atende pelo stdio com um servidor local (o de [`fallback_server`]).
pub fn serve_stdio<H: Handler>(
    server: &Server<H>,
    input: impl Read,
    mut output: impl Write,
) -> io::Result<()> {
    let mut session = server.session();
    let mut input = BufReader::new(input);
    let mut buf = Vec::new();
    while let Some(line) = read_line(&mut input, &mut buf)? {
        if let Some(response) = session.handle_line(&line) {
            output.write_all(response.as_bytes())?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}

/// O processo `--mcp`: liga o stdio ao app, ou responde com o
/// [`Fallback`]. Mensagens de diagnóstico vão para o stderr, que o Claude
/// Desktop guarda no log do servidor.
pub fn run_proxy(
    version: &str,
    info_path: &Path,
    launch: &dyn Fn() -> io::Result<()>,
) -> io::Result<()> {
    match reach_app(info_path, launch, LAUNCH_TIMEOUT) {
        Ok(stream) => {
            eprintln!("dicionario-mcp: conectado ao app");
            pipe(stream, io::stdin(), io::stdout())
        }
        Err(why) => {
            eprintln!("dicionario-mcp: {}", why.message());
            serve_stdio(&fallback_server(version, why), io::stdin(), io::stdout())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Echo(Mutex<Access>);

    impl Handler for Echo {
        fn access(&self) -> Access {
            *self.0.lock().unwrap()
        }
        fn call(&self, tool: &str, _args: Map<String, Value>) -> Result<ToolOutput, String> {
            Ok(ToolOutput::Text(format!("ok {tool}")))
        }
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mcp-core-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn start(access: Access) -> (Arc<Server<Echo>>, Listener, ConnectionInfo) {
        let server = Arc::new(Server::new("0.0.1", Echo(Mutex::new(access))));
        let listener = Listener::start(server.clone()).unwrap();
        let info = ConnectionInfo {
            pid: std::process::id(),
            access,
            port: Some(listener.port()),
            token: Some(listener.token().to_string()),
            updated_at: now_ms(),
        };
        (server, listener, info)
    }

    fn request(stream: &TcpStream, msg: Value) -> Value {
        let mut w = stream.try_clone().unwrap();
        writeln!(w, "{msg}").unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    #[test]
    fn info_file_round_trips() {
        let dir = temp("info");
        let path = dir.join(CONNECTION_FILE);
        let info = ConnectionInfo {
            pid: 7,
            access: Access::ReadWrite,
            port: Some(5000),
            token: Some("ab".into()),
            updated_at: 1,
        };
        write_info(&path, &info).unwrap();
        assert_eq!(read_info(&path), Some(info));
        fs::write(&path, "{").unwrap();
        assert_eq!(read_info(&path), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tokens_are_random_hex() {
        let a = new_token().unwrap();
        let b = new_token().unwrap();
        assert_eq!(a.len(), 64);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
        assert!(same_token(&a, &a.clone()));
        assert!(!same_token(&a, &b));
        assert!(!same_token("ab", "abc"));
    }

    #[test]
    fn listener_requires_the_token() {
        let (_server, listener, mut info) = start(Access::ReadOnly);
        let stream = connect(&info).unwrap();
        let r = request(&stream, json!({"jsonrpc":"2.0","id":1,"method":"ping"}));
        assert!(r["result"].is_object());
        let r = request(
            &stream,
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"estado_do_app"}}),
        );
        assert_eq!(r["result"]["content"][0]["text"], "ok estado_do_app");

        info.token = Some("0".repeat(64));
        let err = connect(&info).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        drop(listener);
    }

    #[test]
    fn reach_app_connects_without_launching() {
        let dir = temp("reach");
        let path = dir.join(CONNECTION_FILE);
        let (_server, _listener, info) = start(Access::ReadOnly);
        write_info(&path, &info).unwrap();
        let launched = AtomicBool::new(false);
        let launch = || {
            launched.store(true, Ordering::SeqCst);
            Ok(())
        };
        assert!(reach_app(&path, &launch, Duration::from_secs(1)).is_ok());
        assert!(!launched.load(Ordering::SeqCst));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reach_app_launches_and_waits() {
        let dir = temp("launch");
        let path = dir.join(CONNECTION_FILE);
        let (_server, _listener, info) = start(Access::ReadWrite);
        // "Abrir o app" grava o arquivo um pouco depois, como o app de verdade.
        let launch = || {
            let path = path.clone();
            let info = info.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(300));
                write_info(&path, &info).unwrap();
            });
            Ok(())
        };
        assert!(reach_app(&path, &launch, Duration::from_secs(5)).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reach_app_reports_off_and_missing() {
        let dir = temp("off");
        let path = dir.join(CONNECTION_FILE);
        let off = ConnectionInfo {
            pid: 1,
            access: Access::Off,
            port: None,
            token: None,
            updated_at: now_ms(),
        };
        write_info(&path, &off).unwrap();
        let launch = || Ok(());
        assert_eq!(
            reach_app(&path, &launch, Duration::from_secs(3)).unwrap_err(),
            Unavailable::Off
        );
        fs::remove_file(&path).unwrap();
        assert!(matches!(
            reach_app(&path, &launch, Duration::from_millis(500)).unwrap_err(),
            Unavailable::NotRunning(_)
        ));
        let fail = || Err(io::Error::other("sem exe"));
        assert!(matches!(
            reach_app(&path, &fail, Duration::from_millis(500)).unwrap_err(),
            Unavailable::NotRunning(m) if m.contains("sem exe")
        ));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pipe_forwards_lines_both_ways() {
        let (_server, _listener, info) = start(Access::ReadOnly);
        let stream = connect(&info).unwrap();
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#
        );
        let mut out = Vec::new();
        // O fim do stdin fecha a conexão e `pipe` termina.
        pipe(stream, io::Cursor::new(input.as_bytes().to_vec()), &mut out).unwrap();
        let lines: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["result"]["protocolVersion"], "2025-06-18");
        assert!(lines[1]["result"]["tools"].as_array().unwrap().len() > 5);
    }

    #[test]
    fn fallback_explains_the_problem() {
        let server = fallback_server("0.0.1", Unavailable::Off);
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"estado_do_app"}}"#,
            "\n"
        );
        let mut out = Vec::new();
        serve_stdio(&server, input.as_bytes(), &mut out).unwrap();
        let lines: Vec<Value> = String::from_utf8(out)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines[0]["result"]["tools"].as_array().unwrap().len(), 1);
        assert_eq!(lines[1]["result"]["isError"], true);
        assert!(
            lines[1]["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("desligado")
        );
    }

    #[test]
    fn data_dir_matches_tauri_layout() {
        let dir = app_data_dir("io.example.app").unwrap();
        assert!(dir.ends_with("io.example.app"));
    }
}
