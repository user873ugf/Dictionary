//! Ferramentas MCP de flashcards (baralhos e exportação para o Anki), em
//! cima do crate `flashcards-core` do PR 7A.

use serde_json::{Map, Value};
use tauri::AppHandle;

use mcp_core::ToolOutput;

pub fn call(_app: &AppHandle, tool: &str, _a: &Map<String, Value>, _now: u64) -> Result<ToolOutput, String> {
    Err(format!("{tool}: os baralhos ainda não estão disponíveis nesta versão do app."))
}
