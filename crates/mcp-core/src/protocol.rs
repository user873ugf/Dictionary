//! JSON-RPC 2.0 e os métodos do MCP que o app atende.
//!
//! O servidor é "de duas gerações": responde ao `initialize` das versões até
//! `2025-11-25` (o que o Claude Desktop usa hoje) e também a pedidos sem
//! estado da `2026-07-28`, que trazem a versão no `_meta` de cada pedido e
//! começam (ou não) pelo `server/discover`. Só há ferramentas: nada de
//! recursos, prompts ou pedidos do servidor ao cliente.

use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::Access;
use crate::catalog::{self, Tool};

/// A versão sem `initialize`.
pub const MODERN_VERSION: &str = "2026-07-28";

/// Versões com `initialize`, a mais nova primeiro.
pub const LEGACY_VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

pub const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
pub const META_SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";

/// Códigos de erro do JSON-RPC e do MCP.
pub mod code {
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const UNSUPPORTED_VERSION: i64 = -32022;
}

/// Quanto tempo o cliente pode guardar a lista de ferramentas.
const LIST_TTL_MS: u64 = 60_000;

/// Todas as versões aceitas, a mais nova primeiro.
pub fn supported_versions() -> Vec<&'static str> {
    std::iter::once(MODERN_VERSION)
        .chain(LEGACY_VERSIONS)
        .collect()
}

/// Resultado de uma ferramenta.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolOutput {
    /// Dados, que vão como JSON para o modelo.
    Data(Value),
    /// Texto pronto (mensagem curta).
    Text(String),
}

impl<T: Serialize> From<&T> for ToolOutput {
    fn from(value: &T) -> Self {
        ToolOutput::Data(serde_json::to_value(value).unwrap_or(Value::Null))
    }
}

/// Quem executa as ferramentas: o app (ou, na ponte, a resposta de "app
/// fechado").
pub trait Handler: Send + Sync {
    /// O modo atual (lido a cada pedido: muda quando o usuário salva as
    /// Configurações).
    fn access(&self) -> Access;

    /// Executa a ferramenta. `Err` é um erro para o modelo ler ("o corretor
    /// não está instalado"), não um erro de protocolo.
    fn call(&self, tool: &str, args: Map<String, Value>) -> Result<ToolOutput, String>;
}

/// Identidade e ferramentas do servidor, compartilhadas pelas conexões.
pub struct Server<H> {
    pub name: String,
    pub title: String,
    pub version: String,
    pub instructions: String,
    pub tools: Vec<Tool>,
    pub handler: H,
}

impl<H: Handler> Server<H> {
    /// O servidor do app, com todas as ferramentas do [`catalog`].
    pub fn new(version: &str, handler: H) -> Server<H> {
        Server {
            name: "dicionario".into(),
            title: "Dicionário".into(),
            version: version.into(),
            instructions: INSTRUCTIONS.into(),
            tools: catalog::tools(),
            handler,
        }
    }

    pub fn session(&self) -> Session<'_, H> {
        Session {
            server: self,
            legacy_version: None,
        }
    }

    /// As ferramentas que o modo atual permite.
    pub fn visible_tools(&self) -> Vec<&Tool> {
        let access = self.handler.access();
        self.tools.iter().filter(|t| access.allows(t)).collect()
    }

    fn server_info(&self) -> Value {
        json!({"name": self.name, "title": self.title, "version": self.version})
    }
}

const INSTRUCTIONS: &str = "Servidor do app Dicionário (dicionário e tradutor offline inglês/português, \
com corretor de texto). Dá acesso ao histórico de buscas, traduções e erros do corretor do usuário, \
às estatísticas e aos favoritos, e às funções de consulta, tradução e correção. \
As consultas feitas por aqui não entram no histórico do usuário. \
Os flashcards não ficam no app: gerar_cartoes mostra os cartões do histórico e exportar_csv grava o CSV \
para o Anki ou outro app (com os filtros do histórico, ou com cartões escritos por você, por exemplo a partir \
de erros_do_corretor). \
Se uma ferramenta de escrita não aparecer, o MCP está em somente leitura nas Configurações do app.";

/// Uma conexão (um processo do cliente).
pub struct Session<'a, H> {
    server: &'a Server<H>,
    /// Versão combinada no `initialize`, se o cliente usou a geração antiga.
    legacy_version: Option<String>,
}

fn error(id: Value, code: i64, message: impl Into<String>, data: Option<Value>) -> Value {
    let mut err = json!({"code": code, "message": message.into()});
    if let Some(data) = data {
        err["data"] = data;
    }
    json!({"jsonrpc": "2.0", "id": id, "error": err})
}

impl<H: Handler> Session<'_, H> {
    /// Trata uma linha recebida. Devolve a resposta (sem a quebra de linha),
    /// ou `None` para notificações.
    pub fn handle_line(&mut self, line: &str) -> Option<String> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        let response = match serde_json::from_str::<Value>(line) {
            Ok(msg) => self.handle(msg),
            Err(e) => Some(error(
                Value::Null,
                code::PARSE_ERROR,
                format!("JSON inválido: {e}"),
                None,
            )),
        };
        response.map(|r| r.to_string())
    }

    /// Trata uma mensagem já lida.
    pub fn handle(&mut self, msg: Value) -> Option<Value> {
        let Value::Object(msg) = msg else {
            return Some(error(
                Value::Null,
                code::INVALID_REQUEST,
                "esperava um objeto JSON-RPC",
                None,
            ));
        };
        let method = msg.get("method").and_then(Value::as_str);
        let id = msg.get("id").cloned();
        let (Some(method), Some(id)) = (method, id) else {
            // Notificação (sem id) ou resposta a algo que não pedimos: nada a responder.
            return match (method, msg.get("id")) {
                (None, Some(id)) if !msg.contains_key("result") && !msg.contains_key("error") => {
                    Some(error(
                        id.clone(),
                        code::INVALID_REQUEST,
                        "falta o método",
                        None,
                    ))
                }
                _ => None,
            };
        };
        let params = match msg.get("params") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(p)) => p.clone(),
            Some(_) => {
                return Some(error(
                    id,
                    code::INVALID_PARAMS,
                    "params deve ser um objeto",
                    None,
                ));
            }
        };

        if method == "initialize" {
            return Some(self.initialize(id, &params));
        }

        // Geração nova: a versão vem em cada pedido.
        let requested = params
            .get("_meta")
            .and_then(|m| m.get(META_VERSION))
            .and_then(Value::as_str);
        let modern = match requested {
            Some(v) if v == MODERN_VERSION => true,
            Some(v) if LEGACY_VERSIONS.contains(&v) && self.legacy_version.is_some() => false,
            Some(v) => {
                return Some(error(
                    id,
                    code::UNSUPPORTED_VERSION,
                    "Unsupported protocol version",
                    Some(json!({"supported": [MODERN_VERSION], "requested": v})),
                ));
            }
            None => false,
        };

        let result = match method {
            "server/discover" => Ok(self.discover()),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(self.list_tools()),
            "tools/call" => self.call_tool(&params),
            "resources/list" => Ok(json!({"resources": []})),
            "resources/templates/list" => Ok(json!({"resourceTemplates": []})),
            "prompts/list" => Ok(json!({"prompts": []})),
            _ => Err((
                code::METHOD_NOT_FOUND,
                format!("método desconhecido: {method}"),
            )),
        };
        Some(match result {
            Ok(mut result) => {
                result["resultType"] = json!("complete");
                if modern {
                    result["_meta"] = json!({META_SERVER_INFO: self.server.server_info()});
                }
                json!({"jsonrpc": "2.0", "id": id, "result": result})
            }
            Err((code, message)) => error(id, code, message, None),
        })
    }

    fn capabilities(&self) -> Value {
        json!({"tools": {"listChanged": false}})
    }

    fn initialize(&mut self, id: Value, params: &Map<String, Value>) -> Value {
        let requested = params
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or(LEGACY_VERSIONS[0]);
        // Uma versão que não conhecemos recebe a mais nova; o cliente decide.
        let version = LEGACY_VERSIONS
            .iter()
            .find(|v| **v == requested)
            .copied()
            .unwrap_or(LEGACY_VERSIONS[0]);
        self.legacy_version = Some(version.to_string());
        json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": version,
                "capabilities": self.capabilities(),
                "serverInfo": self.server.server_info(),
                "instructions": self.server.instructions,
            }
        })
    }

    fn discover(&self) -> Value {
        json!({
            "supportedVersions": supported_versions(),
            "capabilities": self.capabilities(),
            "instructions": self.server.instructions,
            "ttlMs": LIST_TTL_MS,
            "cacheScope": "private",
        })
    }

    fn list_tools(&self) -> Value {
        let tools: Vec<Value> = self
            .server
            .visible_tools()
            .into_iter()
            .map(Tool::to_json)
            .collect();
        json!({"tools": tools, "ttlMs": LIST_TTL_MS, "cacheScope": "private"})
    }

    fn call_tool(&self, params: &Map<String, Value>) -> Result<Value, (i64, String)> {
        let name = params.get("name").and_then(Value::as_str).ok_or((
            code::INVALID_PARAMS,
            "falta o nome da ferramenta".to_string(),
        ))?;
        let tool = self
            .server
            .tools
            .iter()
            .find(|t| t.name == name)
            .ok_or_else(|| {
                (
                    code::INVALID_PARAMS,
                    format!("ferramenta desconhecida: {name}"),
                )
            })?;
        let args = match params.get("arguments") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(a)) => a.clone(),
            Some(_) => {
                return Err((code::INVALID_PARAMS, "arguments deve ser um objeto".into()));
            }
        };
        let access = self.server.handler.access();
        if !access.allows(tool) {
            let message = match access {
                Access::Off => "O MCP está desligado nas Configurações do Dicionário.".to_string(),
                _ => format!(
                    "A ferramenta {name} grava dados, e o MCP está em \"somente leitura\". \
                     Para liberar, o usuário escolhe \"leitura e escrita\" em Configurações > \
                     Claude e assistentes (MCP) no app."
                ),
            };
            return Ok(tool_error(&message));
        }
        Ok(match self.server.handler.call(name, args) {
            Ok(ToolOutput::Text(text)) => json!({
                "content": [{"type": "text", "text": text}],
                "isError": false,
            }),
            Ok(ToolOutput::Data(data)) => {
                let text = serde_json::to_string_pretty(&data).unwrap_or_default();
                let mut result = json!({
                    "content": [{"type": "text", "text": text}],
                    "isError": false,
                });
                if data.is_object() {
                    result["structuredContent"] = data;
                }
                result
            }
            Err(message) => tool_error(&message),
        })
    }
}

fn tool_error(message: &str) -> Value {
    json!({
        "content": [{"type": "text", "text": message}],
        "isError": true,
    })
}

/// Lê argumentos das ferramentas com mensagens em português.
pub mod args {
    use serde_json::{Map, Value};

    pub fn str<'a>(args: &'a Map<String, Value>, key: &str) -> Result<&'a str, String> {
        match args.get(key) {
            Some(Value::String(s)) if !s.trim().is_empty() => Ok(s),
            Some(Value::String(_)) => Err(format!("o campo `{key}` está vazio")),
            Some(_) => Err(format!("o campo `{key}` deve ser texto")),
            None => Err(format!("falta o campo `{key}`")),
        }
    }

    pub fn opt_str<'a>(args: &'a Map<String, Value>, key: &str) -> Result<Option<&'a str>, String> {
        match args.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
            Some(Value::String(s)) => Ok(Some(s)),
            Some(_) => Err(format!("o campo `{key}` deve ser texto")),
        }
    }

    pub fn opt_u64(args: &Map<String, Value>, key: &str) -> Result<Option<u64>, String> {
        match args.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v
                .as_u64()
                .or_else(|| v.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64))
                .map(Some)
                .ok_or_else(|| format!("o campo `{key}` deve ser um número inteiro positivo")),
        }
    }

    pub fn u64_or(
        args: &Map<String, Value>,
        key: &str,
        default: u64,
        max: u64,
    ) -> Result<u64, String> {
        Ok(opt_u64(args, key)?.unwrap_or(default).clamp(1, max))
    }

    pub fn i64(args: &Map<String, Value>, key: &str) -> Result<i64, String> {
        args.get(key)
            .and_then(Value::as_i64)
            .ok_or_else(|| format!("falta o campo `{key}` (número inteiro)"))
    }

    pub fn bool_or(args: &Map<String, Value>, key: &str, default: bool) -> Result<bool, String> {
        match args.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(Value::Bool(b)) => Ok(*b),
            Some(_) => Err(format!("o campo `{key}` deve ser true ou false")),
        }
    }

    /// `desde_dias` em milissegundos desde 1970, a partir de `now_ms`.
    pub fn since_ms(args: &Map<String, Value>, now_ms: u64) -> Result<Option<u64>, String> {
        Ok(opt_u64(args, "desde_dias")?
            .filter(|d| *d > 0)
            .map(|d| now_ms.saturating_sub(d.saturating_mul(86_400_000))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Fake {
        access: Mutex<Access>,
    }

    impl Handler for Fake {
        fn access(&self) -> Access {
            *self.access.lock().unwrap()
        }
        fn call(&self, tool: &str, args: Map<String, Value>) -> Result<ToolOutput, String> {
            match tool {
                "estado_do_app" => Ok(ToolOutput::Data(json!({"ok": true}))),
                "consultar_verbete" => {
                    let w = args::str(&args, "palavra")?;
                    Ok(ToolOutput::Text(format!("verbete de {w}")))
                }
                _ => Err("não implementada".into()),
            }
        }
    }

    fn server(access: Access) -> Server<Fake> {
        Server::new(
            "1.2.3",
            Fake {
                access: Mutex::new(access),
            },
        )
    }

    fn ask(session: &mut Session<'_, Fake>, msg: Value) -> Value {
        let line = session.handle_line(&msg.to_string()).expect("resposta");
        serde_json::from_str(&line).unwrap()
    }

    fn tool_names(resp: &Value) -> Vec<String> {
        resp["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn legacy_handshake_and_tool_call() {
        let srv = server(Access::ReadOnly);
        let mut s = srv.session();
        let r = ask(
            &mut s,
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
                "protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}),
        );
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(r["result"]["serverInfo"]["name"], "dicionario");
        assert_eq!(r["result"]["serverInfo"]["version"], "1.2.3");
        assert!(r["result"]["capabilities"]["tools"].is_object());

        assert_eq!(
            s.handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
            None
        );

        let r = ask(
            &mut s,
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        );
        let names = tool_names(&r);
        assert!(names.contains(&"consultar_verbete".to_string()));
        assert!(!names.contains(&"exportar_csv".to_string()));
        assert_eq!(r["result"]["tools"][0]["annotations"]["readOnlyHint"], true);

        let r = ask(
            &mut s,
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{
                "name":"consultar_verbete","arguments":{"palavra":"went"}}}),
        );
        assert_eq!(r["result"]["isError"], false);
        assert_eq!(r["result"]["content"][0]["text"], "verbete de went");

        let r = ask(
            &mut s,
            json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{
                "name":"estado_do_app","arguments":{}}}),
        );
        assert_eq!(r["result"]["structuredContent"]["ok"], true);
    }

    #[test]
    fn unknown_legacy_version_gets_the_newest() {
        let srv = server(Access::ReadOnly);
        let mut s = srv.session();
        let r = ask(
            &mut s,
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2099-01-01"}}),
        );
        assert_eq!(r["result"]["protocolVersion"], LEGACY_VERSIONS[0]);
    }

    #[test]
    fn modern_requests_without_handshake() {
        let srv = server(Access::ReadWrite);
        let mut s = srv.session();
        let meta = json!({META_VERSION: MODERN_VERSION});
        let r = ask(
            &mut s,
            json!({"jsonrpc":"2.0","id":"d","method":"server/discover","params":{"_meta": meta}}),
        );
        assert_eq!(r["result"]["supportedVersions"][0], MODERN_VERSION);
        assert_eq!(r["result"]["resultType"], "complete");
        assert_eq!(r["result"]["_meta"][META_SERVER_INFO]["name"], "dicionario");

        let r = ask(
            &mut s,
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{"_meta": meta}}),
        );
        assert!(tool_names(&r).contains(&"exportar_csv".to_string()));
        assert_eq!(r["result"]["cacheScope"], "private");

        let r = ask(
            &mut s,
            json!({"jsonrpc":"2.0","id":3,"method":"tools/list","params":{"_meta": {META_VERSION: "1900-01-01"}}}),
        );
        assert_eq!(r["error"]["code"], code::UNSUPPORTED_VERSION);
        assert_eq!(r["error"]["data"]["requested"], "1900-01-01");
    }

    #[test]
    fn access_controls_tools() {
        let srv = server(Access::ReadOnly);
        let mut s = srv.session();
        // Ferramenta de escrita em somente leitura: erro para o modelo ler.
        let r = ask(
            &mut s,
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
                "name":"exportar_csv","arguments":{}}}),
        );
        assert_eq!(r["result"]["isError"], true);
        assert!(
            r["result"]["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("somente leitura")
        );

        *srv.handler.access.lock().unwrap() = Access::Off;
        let r = ask(
            &mut s,
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        );
        assert!(tool_names(&r).is_empty());
        let r = ask(
            &mut s,
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"estado_do_app"}}),
        );
        assert_eq!(r["result"]["isError"], true);
    }

    #[test]
    fn errors() {
        let srv = server(Access::ReadOnly);
        let mut s = srv.session();
        let r: Value = serde_json::from_str(&s.handle_line("{nada").unwrap()).unwrap();
        assert_eq!(r["error"]["code"], code::PARSE_ERROR);
        let r = ask(&mut s, json!({"jsonrpc":"2.0","id":1,"method":"x/y"}));
        assert_eq!(r["error"]["code"], code::METHOD_NOT_FOUND);
        let r = ask(
            &mut s,
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"nao_existe"}}),
        );
        assert_eq!(r["error"]["code"], code::INVALID_PARAMS);
        // Erro da ferramenta (argumento faltando) volta como isError.
        let r = ask(
            &mut s,
            json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"consultar_verbete","arguments":{}}}),
        );
        assert_eq!(r["result"]["isError"], true);
        assert_eq!(r["result"]["content"][0]["text"], "falta o campo `palavra`");
        let r = ask(&mut s, json!({"jsonrpc":"2.0","id":4,"method":"ping"}));
        assert!(r["result"].is_object());
        // Resposta do cliente a algo: ignorada.
        assert_eq!(
            s.handle_line(r#"{"jsonrpc":"2.0","id":9,"result":{}}"#),
            None
        );
    }

    #[test]
    fn since_days() {
        let mut a = Map::new();
        assert_eq!(args::since_ms(&a, 10 * 86_400_000).unwrap(), None);
        a.insert("desde_dias".into(), json!(3));
        assert_eq!(
            args::since_ms(&a, 10 * 86_400_000).unwrap(),
            Some(7 * 86_400_000)
        );
        a.insert("desde_dias".into(), json!("x"));
        assert!(args::since_ms(&a, 0).is_err());
    }
}
