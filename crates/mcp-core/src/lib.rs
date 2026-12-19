//! Servidor MCP ([Model Context Protocol](https://modelcontextprotocol.io/))
//! do Dicionário, sem depender do Tauri.
//!
//! O Claude Desktop (e outros clientes MCP) abre o executável do app com
//! `--mcp` e conversa com ele pelo stdio. Esse processo não abre janela nem
//! carrega dicionários: é só uma ponte ([`bridge::run_proxy`]) que passa as
//! mensagens para o app que está na bandeja, por uma conexão TCP local
//! (`127.0.0.1`) protegida por uma chave aleatória. Assim o servidor usa os
//! dicionários, o tradutor e o corretor que o app já abriu, e o que o Claude
//! grava (favoritos, baralhos) aparece na hora na janela.
//!
//! - [`protocol`]: JSON-RPC e os métodos do MCP, nas duas gerações do
//!   protocolo (com `initialize`, até 2025-11-25, e sem estado, 2026-07-28);
//! - [`catalog`]: as ferramentas, com o esquema dos argumentos e se só leem;
//! - [`bridge`]: o arquivo de conexão, o servidor TCP do app e a ponte.

pub mod bridge;
pub mod catalog;
pub mod protocol;

use serde::{Deserialize, Serialize};

pub use catalog::{Tool, tools};
pub use protocol::{Handler, Server, Session, ToolOutput};

/// Argumento da linha de comando que abre a ponte MCP em vez do app.
pub const MCP_ARG: &str = "--mcp";

/// Argumento que a ponte usa para abrir o app quando ele está fechado: o app
/// abre só na bandeja e, se já estiver aberto, não mostra a janela.
pub const WAKE_ARG: &str = "--mcp-wake";

/// O que o MCP pode fazer, escolhido nas Configurações.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    /// Desligado: o app não aceita conexões.
    #[default]
    Off,
    /// Só consultas: ler o histórico, buscar, traduzir, corrigir.
    ReadOnly,
    /// Também grava: favoritos, baralhos e arquivos exportados.
    ReadWrite,
}

impl Access {
    pub fn allows(self, tool: &Tool) -> bool {
        match self {
            Access::Off => false,
            Access::ReadOnly => tool.read_only,
            Access::ReadWrite => true,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Access::Off => "desligado",
            Access::ReadOnly => "somente leitura",
            Access::ReadWrite => "leitura e escrita",
        }
    }
}
