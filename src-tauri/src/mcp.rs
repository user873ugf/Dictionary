//! Servidor MCP do app: deixa o Claude Desktop (e outros clientes MCP) ler
//! o histórico, as estatísticas e os favoritos, consultar, traduzir e
//! corrigir, e criar baralhos de flashcards.
//!
//! O protocolo e a ponte ficam no crate `mcp-core`. Aqui ficam:
//! - [`run_proxy`]: o processo `dicionario.exe --mcp` que o cliente abre;
//! - [`apply`]: liga, desliga ou troca o modo do servidor conforme as
//!   Configurações e grava o arquivo de conexão (`mcp.json`);
//! - [`AppTools`]: as ferramentas, chamando os mesmos módulos da interface;
//! - os comandos da seção "Claude e assistentes (MCP)" das Configurações,
//!   inclusive o que adiciona o servidor ao Claude Desktop.
//!
//! As consultas feitas pelo MCP não entram no histórico, para não misturar
//! as buscas do Claude com as do usuário nas Estatísticas.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dict_core::{BilingualResult, Language, LookupResult};
use mcp_core::bridge::{self, CONNECTION_FILE, ConnectionInfo, Listener};
use mcp_core::protocol::args;
use mcp_core::{Access, Handler, MCP_ARG, Server, ToolOutput, WAKE_ARG};
use serde::Serialize;
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Manager, Runtime};

use crate::SettingsState;
use crate::library::{self, Kind, StatsQuery};

/// Identificador do app (`tauri.conf.json`), para a ponte achar a pasta de
/// dados sem abrir o Tauri.
pub const IDENTIFIER: &str = "io.github.user873ugf.dicionario";

/// Nome do servidor no `claude_desktop_config.json`.
pub const SERVER_KEY: &str = "dicionario";

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Este processo foi aberto como ponte MCP?
pub fn is_proxy_invocation() -> bool {
    std::env::args().skip(1).any(|a| a == MCP_ARG)
}

/// Roda a ponte entre o stdio e o app (abrindo o app se preciso) e sai.
pub fn run_proxy() {
    let Some(dir) = bridge::app_data_dir(IDENTIFIER) else {
        eprintln!("dicionario-mcp: não achei a pasta de dados do app");
        std::process::exit(1);
    };
    if let Err(e) = bridge::run_proxy(VERSION, &dir.join(CONNECTION_FILE), &launch_app) {
        eprintln!("dicionario-mcp: {e}");
        std::process::exit(1);
    }
}

/// Abre o app na bandeja, solto deste processo (o cliente pode fechar a
/// ponte sem fechar o app) e sem herdar o stdio.
fn launch_app() -> std::io::Result<()> {
    use std::process::{Command, Stdio};
    let exe = std::env::current_exe()?;
    let command = || {
        let mut c = Command::new(&exe);
        c.arg(WAKE_ARG)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        let base = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
        // Sair do "job" do cliente, senão o app fecharia junto com ele.
        // Nem todo job permite; aí abre dentro dele mesmo.
        match command()
            .creation_flags(base | CREATE_BREAKAWAY_FROM_JOB)
            .spawn()
        {
            Ok(_) => Ok(()),
            Err(_) => command().creation_flags(base).spawn().map(|_| ()),
        }
    }
    #[cfg(not(windows))]
    {
        command().spawn().map(|_| ())
    }
}

/// Servidor e conexões, no estado do app.
pub struct McpState {
    server: Arc<Server<AppTools>>,
    listener: Mutex<Option<Listener>>,
    info_path: Option<PathBuf>,
}

impl McpState {
    pub fn new(app: &AppHandle) -> McpState {
        McpState {
            server: Arc::new(Server::new(VERSION, AppTools { app: app.clone() })),
            listener: Mutex::new(None),
            info_path: app
                .path()
                .app_data_dir()
                .ok()
                .map(|d| d.join(CONNECTION_FILE)),
        }
    }
}

fn current_access(app: &AppHandle) -> Access {
    app.state::<SettingsState>().current.lock().unwrap().mcp
}

/// Liga, desliga ou mantém o servidor conforme as Configurações e grava o
/// arquivo de conexão. Devolve o erro, se não conseguiu abrir.
pub fn apply(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<McpState>();
    let access = current_access(app);
    let mut listener = state.listener.lock().unwrap();
    let mut error = None;
    match access {
        Access::Off => {
            listener.take();
        }
        _ if listener.is_none() => match Listener::start(state.server.clone()) {
            Ok(l) => *listener = Some(l),
            Err(e) => error = Some(format!("não consegui abrir o servidor MCP: {e}")),
        },
        _ => {}
    }
    if let Some(path) = &state.info_path {
        let info = ConnectionInfo {
            pid: std::process::id(),
            access: if listener.is_some() {
                access
            } else {
                Access::Off
            },
            port: listener.as_ref().map(Listener::port),
            token: listener.as_ref().map(|l| l.token().to_string()),
            updated_at: bridge::now_ms(),
        };
        if let Err(e) = bridge::write_info(path, &info) {
            error.get_or_insert(format!("não consegui gravar {}: {e}", path.display()));
        }
    }
    if let Some(e) = &error {
        eprintln!("mcp: {e}");
    }
    error.map_or(Ok(()), Err)
}

/// Fecha o servidor e apaga o arquivo de conexão (ao sair do app).
pub fn shutdown<R: Runtime>(app: &AppHandle<R>) {
    let state = app.state::<McpState>();
    state.listener.lock().unwrap().take();
    if let Some(path) = &state.info_path {
        let _ = fs::remove_file(path);
    }
}

/// As ferramentas do [`mcp_core::catalog`], executadas no app.
pub struct AppTools {
    app: AppHandle,
}

impl Handler for AppTools {
    fn access(&self) -> Access {
        current_access(&self.app)
    }

    fn call(&self, tool: &str, a: Map<String, Value>) -> Result<ToolOutput, String> {
        let app = self.app.clone();
        let now = bridge::now_ms();
        match tool {
            "estado_do_app" => Ok(ToolOutput::Data(status(&app))),
            "buscar_historico" => {
                let kind = args::opt_str(&a, "tipo")?
                    .map(|k| Kind::parse(k).ok_or(format!("tipo desconhecido: {k}")))
                    .transpose()?;
                let since = args::since_ms(&a, now)?;
                let limit = args::u64_or(&a, "limite", 50, 500)? as usize;
                let filter = args::opt_str(&a, "filtro")?.map(str::to_string);
                let items = library::get_history(app, kind, filter)?;
                let items: Vec<_> = items
                    .into_iter()
                    .filter(|i| since.is_none_or(|s| i.at >= s))
                    .take(limit)
                    .collect();
                Ok(ToolOutput::Data(
                    json!({"itens": items, "total": items.len()}),
                ))
            }
            "estatisticas" => {
                let query = StatsQuery {
                    since: args::since_ms(&a, now)?,
                    tz_offset_min: 0,
                    limit: args::u64_or(&a, "limite", 20, 100)? as usize,
                    bucket_days: if args::bool_or(&a, "por_semana", false)? {
                        7
                    } else {
                        1
                    },
                };
                Ok((&library::get_stats(app, query)?).into())
            }
            "erros_do_corretor" => {
                let query = history_core::ErrorQuery {
                    since: args::since_ms(&a, now)?,
                    category: args::opt_str(&a, "categoria")?.map(str::to_string),
                    lang: args::opt_str(&a, "idioma")?.map(str::to_string),
                    limit: args::u64_or(&a, "limite", 30, 500)? as usize,
                };
                let errors = library::with_store(&app, |s| s.errors(&query))?;
                Ok(ToolOutput::Data(
                    json!({"erros": errors, "total": errors.len()}),
                ))
            }
            "listar_favoritos" => {
                let favorites = library::get_favorites(app);
                Ok(ToolOutput::Data(json!({"favoritos": favorites})))
            }
            "consultar_verbete" => {
                let word = args::str(&a, "palavra")?.to_string();
                let r = tauri::async_runtime::block_on(crate::dictionary::lookup(app, word))?;
                if r.status.packs.is_empty() {
                    return Err("Nenhum dicionário está instalado no app.".into());
                }
                Ok(ToolOutput::Data(json!({
                    "resultados": r.results.iter().map(compact_lookup).collect::<Vec<_>>()
                })))
            }
            "traduzir_palavra" => {
                let word = args::str(&a, "palavra")?.to_string();
                let r =
                    tauri::async_runtime::block_on(crate::dictionary::translate_word(app, word))?;
                if r.status.bilingual.is_empty() {
                    return Err("O dicionário bilíngue (en-pt) não está instalado no app.".into());
                }
                Ok(ToolOutput::Data(json!({
                    "resultados": r.results.iter().map(compact_bilingual).collect::<Vec<_>>()
                })))
            }
            "conjugar_verbo" => {
                let verb = args::str(&a, "verbo")?.to_string();
                let language = parse_language(args::str(&a, "idioma")?)?;
                match tauri::async_runtime::block_on(crate::dictionary::conjugate(
                    app,
                    language,
                    verb.clone(),
                ))? {
                    Some(c) => Ok((&c).into()),
                    None => Err(format!("Não achei a conjugação de \"{verb}\".")),
                }
            }
            "traduzir_texto" => {
                let text = args::str(&a, "texto")?.to_string();
                let source = args::opt_str(&a, "de")?.map(parse_language).transpose()?;
                let r = tauri::async_runtime::block_on(crate::translator::translate_text(
                    app, text, source,
                ))?;
                match (r.translation, r.error) {
                    (Some(t), _) => Ok(ToolOutput::Data(json!({
                        "de": r.source, "para": r.target, "traducao": t,
                    }))),
                    (None, e) => Err(e.unwrap_or_else(|| "A tradução falhou.".into())),
                }
            }
            "corrigir_texto" => {
                let text = args::str(&a, "texto")?.to_string();
                let language = args::opt_str(&a, "idioma")?.map(str::to_string);
                let r = tauri::async_runtime::block_on(crate::grammar::grammar_check(
                    app, text, language,
                ))?;
                Ok((&r).into())
            }
            "salvar_favorito" => {
                let text = args::str(&a, "texto")?.to_string();
                let on = args::bool_or(&a, "favorito", true)?;
                let is_on = library::set_favorite(app, text.clone(), on)?;
                Ok(ToolOutput::Text(if is_on {
                    format!("\"{text}\" está nos favoritos.")
                } else {
                    format!("\"{text}\" não está nos favoritos.")
                }))
            }
            "gerar_cartoes"
            | "listar_baralhos"
            | "ver_baralho"
            | "criar_baralho"
            | "adicionar_cartoes"
            | "exportar_baralho_csv" => crate::mcp_decks::call(&app, tool, &a, now),
            _ => Err(format!("ferramenta desconhecida: {tool}")),
        }
    }
}

fn parse_language(code: &str) -> Result<Language, String> {
    match code.trim().to_lowercase().as_str() {
        "pt" | "pt-br" | "pt-pt" | "português" | "portugues" => Ok(Language::Pt),
        "en" | "en-us" | "en-gb" | "inglês" | "ingles" => Ok(Language::En),
        other => Err(format!(
            "idioma desconhecido: {other} (use \"pt\" ou \"en\")"
        )),
    }
}

fn status(app: &AppHandle) -> Value {
    let dict =
        tauri::async_runtime::block_on(crate::dictionary::dictionary_status(app.clone())).ok();
    let translator =
        tauri::async_runtime::block_on(crate::translator::translator_status(app.clone())).ok();
    let grammar = crate::grammar::grammar_status(app.clone());
    json!({
        "app": "Dicionário",
        "versao": VERSION,
        "modo_mcp": current_access(app).label(),
        "historico_ligado": app.state::<SettingsState>().current.lock().unwrap().save_history,
        "dicionarios": dict.as_ref().map(|d| d.packs.iter().map(|p| json!({"idioma": p.language, "palavras": p.words})).collect::<Vec<_>>()),
        "bilingues": dict.as_ref().map(|d| d.bilingual.iter().map(|b| format!("{}-{}", b.source.code(), b.target.code())).collect::<Vec<_>>()),
        "tradutor": translator.as_ref().map(|t| t.models.iter().map(|m| serde_json::to_value(m).unwrap_or(Value::Null)).collect::<Vec<_>>()),
        "corretor": serde_json::to_value(&grammar.phase).unwrap_or(Value::Null),
        "erros": dict.iter().flat_map(|d| d.errors.clone())
            .chain(translator.iter().flat_map(|t| t.errors.clone()))
            .collect::<Vec<_>>(),
    })
}

/// Até quantas acepções por verbete e exemplos por acepção vão ao modelo
/// (verbetes como "go" têm dezenas).
const MAX_SENSES: usize = 8;
const MAX_EXAMPLES: usize = 2;
const MAX_TRANSLATIONS: usize = 8;

/// O verbete sem o que só serve à interface (ids, áudio, as traduções do
/// Wiktionary para dezenas de idiomas), para caber no contexto do modelo.
fn compact_lookup(r: &LookupResult) -> Value {
    json!({
        "idioma": r.language,
        "consulta": r.query,
        "corrigido_para": r.corrected,
        "flexoes": r.inflections.iter().map(|i| json!({
            "forma": i.form, "lema": i.lemma, "classe": i.pos, "tags": i.tags,
        })).collect::<Vec<_>>(),
        "verbetes": r.entries.iter().map(|e| json!({
            "palavra": e.word,
            "classe": e.pos_title.as_deref().unwrap_or(&e.pos),
            "remissao": e.is_form_of,
            "ipa": e.pronunciations.iter().filter_map(|p| p.ipa.clone()).take(3).collect::<Vec<_>>(),
            "tags": e.tags,
            "etimologia": e.etymology,
            "acepcoes": e.senses.iter().take(MAX_SENSES).map(|s| json!({
                "definicao": s.gloss,
                "tags": s.tags,
                "exemplos": s.examples.iter().take(MAX_EXAMPLES).map(|x| json!({
                    "texto": x.text, "traducao": x.translation,
                })).collect::<Vec<_>>(),
                "sinonimos": s.synonyms,
            })).collect::<Vec<_>>(),
            "mais_acepcoes": e.senses.len().saturating_sub(MAX_SENSES),
            "sinonimos": e.synonyms,
            "antonimos": e.antonyms,
            "traducoes_pt": e.translations.iter()
                .filter(|t| t.lang == "pt")
                .take(MAX_TRANSLATIONS)
                .map(|t| &t.word)
                .collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "sugestoes": r.suggestions.iter().take(5).map(|s| &s.word).collect::<Vec<_>>(),
    })
}

fn compact_bilingual(r: &BilingualResult) -> Value {
    json!({
        "de": r.source,
        "para": r.target,
        "consulta": r.query,
        "flexoes": r.inflections.iter().map(|i| json!({
            "forma": i.form, "lema": i.lemma, "classe": i.pos,
        })).collect::<Vec<_>>(),
        "verbetes": r.entries.iter().map(|e| json!({
            "palavra": e.word,
            "classe": e.pos_title.as_deref().unwrap_or(&e.pos),
            "traducoes": e.translations.iter().take(MAX_TRANSLATIONS).map(|t| json!({
                "palavra": t.word,
                "sentido": t.sense,
                "frequencia": t.freq,
                "exemplos": t.examples.iter().take(MAX_EXAMPLES).map(|x| json!({
                    "texto": x.text, "traducao": x.translation,
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}

// ---------------------------------------------------------------------------
// Configurações: estado do servidor e ligação com o Claude Desktop.

/// Um `claude_desktop_config.json` encontrado no PC.
#[derive(Debug, Clone, Serialize)]
pub struct ClaudeConfig {
    pub path: String,
    /// O arquivo já existe (senão, a pasta do Claude existe e ele será criado).
    pub exists: bool,
    /// Já tem o servidor do Dicionário apontando para este executável.
    pub configured: bool,
    /// Tem um servidor "dicionario" apontando para outro executável.
    pub outdated: bool,
}

/// Seção MCP das Configurações.
#[derive(Debug, Clone, Serialize)]
pub struct McpView {
    pub access: Access,
    /// O servidor está aceitando conexões.
    pub listening: bool,
    pub error: Option<String>,
    /// Executável que o cliente deve abrir.
    pub command: String,
    pub args: Vec<String>,
    /// O trecho para colar no `claude_desktop_config.json`.
    pub config_snippet: String,
    pub claude_configs: Vec<ClaudeConfig>,
}

fn exe_path() -> String {
    std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

fn server_entry(command: &str) -> Value {
    json!({"command": command, "args": [MCP_ARG]})
}

/// O trecho de configuração com o servidor do app.
pub fn config_snippet(command: &str) -> String {
    serde_json::to_string_pretty(&json!({"mcpServers": {SERVER_KEY: server_entry(command)}}))
        .unwrap_or_default()
}

/// Onde o Claude Desktop guarda a configuração, nas pastas que existem.
/// No Windows há dois lugares: o do instalador `.exe` (`%APPDATA%\Claude`)
/// e o da versão da Microsoft Store/MSIX, que o Windows redireciona para
/// `%LOCALAPPDATA%\Packages\Claude_<id>\LocalCache\Roaming\Claude`.
pub fn claude_config_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(windows) {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("Claude"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA")
            && let Ok(packages) = fs::read_dir(PathBuf::from(local).join("Packages"))
        {
            for p in packages.flatten() {
                if p.file_name().to_string_lossy().starts_with("Claude_") {
                    dirs.push(p.path().join("LocalCache").join("Roaming").join("Claude"));
                }
            }
        }
    } else if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        if cfg!(target_os = "macos") {
            dirs.push(home.join("Library/Application Support/Claude"));
        } else {
            dirs.push(home.join(".config/Claude"));
        }
    }
    dirs.into_iter().filter(|d| d.is_dir()).collect()
}

const CLAUDE_CONFIG_FILE: &str = "claude_desktop_config.json";

fn inspect_config(path: &Path, command: &str) -> ClaudeConfig {
    let entry = fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.get("mcpServers")?.get(SERVER_KEY).cloned());
    let configured = entry.as_ref().is_some_and(|e| *e == server_entry(command));
    ClaudeConfig {
        path: path.display().to_string(),
        exists: path.exists(),
        configured,
        outdated: entry.is_some() && !configured,
    }
}

/// Põe (ou atualiza) o servidor do app no arquivo, sem mexer no resto.
/// Guarda uma cópia do original em `.bak`. Recusa um arquivo que não é JSON
/// válido, para não apagar o que o usuário escreveu.
pub fn add_server_to_config(path: &Path, command: &str) -> Result<(), String> {
    let mut config = match fs::read_to_string(path) {
        Ok(text) if !text.trim().is_empty() => {
            let value: Value = serde_json::from_str(&text).map_err(|e| {
                format!(
                    "{} não é um JSON válido ({e}); corrija ou apague o arquivo e tente de novo.",
                    path.display()
                )
            })?;
            fs::write(path.with_extension("json.bak"), &text).map_err(|e| e.to_string())?;
            value
        }
        _ => json!({}),
    };
    let Some(root) = config.as_object_mut() else {
        return Err(format!("{} não tem um objeto JSON.", path.display()));
    };
    let servers = root.entry("mcpServers").or_insert_with(|| json!({}));
    let Some(servers) = servers.as_object_mut() else {
        return Err("O campo mcpServers do arquivo não é um objeto.".into());
    };
    servers.insert(SERVER_KEY.into(), server_entry(command));
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn mcp_status(app: AppHandle) -> McpView {
    let state = app.state::<McpState>();
    let access = current_access(&app);
    let listening = state.listener.lock().unwrap().is_some();
    let command = exe_path();
    McpView {
        access,
        listening,
        error: (access != Access::Off && !listening).then(|| {
            "O servidor não abriu; veja se outro programa bloqueia conexões locais.".into()
        }),
        args: vec![MCP_ARG.into()],
        config_snippet: config_snippet(&command),
        claude_configs: claude_config_dirs()
            .into_iter()
            .map(|d| inspect_config(&d.join(CLAUDE_CONFIG_FILE), &command))
            .collect(),
        command,
    }
}

/// Adiciona o servidor a todos os arquivos do Claude Desktop encontrados.
/// Devolve os caminhos gravados.
#[tauri::command]
pub fn mcp_add_to_claude() -> Result<Vec<String>, String> {
    let dirs = claude_config_dirs();
    if dirs.is_empty() {
        return Err(
            "Não achei o Claude Desktop neste PC. Instale-o (claude.ai/download), abra-o uma vez \
             e tente de novo, ou copie o trecho de configuração à mão."
                .into(),
        );
    }
    let command = exe_path();
    let mut written = Vec::new();
    for dir in dirs {
        let path = dir.join(CLAUDE_CONFIG_FILE);
        add_server_to_config(&path, &command)?;
        written.push(path.display().to_string());
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("dicionario-mcp-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn adds_server_keeping_other_settings() {
        let dir = temp("cfg");
        let path = dir.join(CLAUDE_CONFIG_FILE);
        fs::write(
            &path,
            r#"{"mcpServers":{"outro":{"command":"x"}},"globalShortcut":"Ctrl+Space"}"#,
        )
        .unwrap();
        add_server_to_config(&path, r"C:\Apps\dicionario.exe").unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["mcpServers"]["outro"]["command"], "x");
        assert_eq!(v["globalShortcut"], "Ctrl+Space");
        assert_eq!(
            v["mcpServers"][SERVER_KEY]["command"],
            r"C:\Apps\dicionario.exe"
        );
        assert_eq!(v["mcpServers"][SERVER_KEY]["args"][0], "--mcp");
        assert!(dir.join("claude_desktop_config.json.bak").exists());

        let c = inspect_config(&path, r"C:\Apps\dicionario.exe");
        assert!(c.configured && !c.outdated);
        let c = inspect_config(&path, r"D:\Outro\dicionario.exe");
        assert!(!c.configured && c.outdated);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn creates_missing_file_and_refuses_broken_json() {
        let dir = temp("cfg2");
        let path = dir.join("Claude").join(CLAUDE_CONFIG_FILE);
        add_server_to_config(&path, "/opt/dicionario").unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["mcpServers"][SERVER_KEY]["command"], "/opt/dicionario");

        fs::write(&path, "{ quebrado").unwrap();
        assert!(add_server_to_config(&path, "/opt/dicionario").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{ quebrado");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn snippet_is_valid_json_with_escaped_windows_path() {
        let s = config_snippet(r"C:\Program Files\Dicionário\dicionario.exe");
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(
            v["mcpServers"]["dicionario"]["command"],
            r"C:\Program Files\Dicionário\dicionario.exe"
        );
        assert!(s.contains(r"C:\\Program Files"));
    }

    #[test]
    fn languages() {
        assert_eq!(parse_language("PT-BR").unwrap(), Language::Pt);
        assert_eq!(parse_language("en").unwrap(), Language::En);
        assert!(parse_language("fr").is_err());
    }
}
