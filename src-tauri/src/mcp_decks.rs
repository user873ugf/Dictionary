//! Ferramentas MCP de flashcards: cartões do histórico, baralhos e
//! exportação para o Anki, em cima de [`crate::flashcards`] (PR 7A).
//!
//! Os baralhos que o Claude cria são os mesmos da aba Baralhos, e o CSV vai
//! para a pasta Downloads como o botão Exportar faz.

use flashcards_core::{Card, CsvOptions, ExportQuery, Source};
use mcp_core::ToolOutput;
use mcp_core::protocol::args;
use serde_json::{Map, Value, json};
use tauri::AppHandle;

use crate::flashcards;

/// Cartões por chamada.
const MAX_CARDS: usize = 1000;
/// Tamanho máximo de um campo do cartão (em caracteres).
const MAX_FIELD: usize = 4000;

pub fn call(
    app: &AppHandle,
    tool: &str,
    a: &Map<String, Value>,
    now: u64,
) -> Result<ToolOutput, String> {
    match tool {
        "gerar_cartoes" => {
            let query = ExportQuery {
                sources: parse_sources(a.get("fontes"))?,
                since: args::since_ms(a, now)?,
                until: None,
                min_count: args::u64_or(a, "minimo_de_vezes", 1, u64::MAX)?,
                limit: args::u64_or(a, "limite", 100, MAX_CARDS as u64)? as usize,
            };
            let set = tauri::async_runtime::block_on(flashcards::export(app, query))?;
            Ok((&set).into())
        }
        "listar_baralhos" => {
            let decks = flashcards::with_decks(app, |d| d.list())?;
            Ok(ToolOutput::Data(json!({"baralhos": decks})))
        }
        "ver_baralho" => {
            let id = args::i64(a, "baralho_id")?;
            let (deck, cards) = flashcards::with_decks(app, |d| Ok((d.get(id)?, d.cards(id)?)))?;
            Ok(ToolOutput::Data(json!({"baralho": deck, "cartoes": cards})))
        }
        "criar_baralho" => {
            let name = args::str(a, "nome")?.trim().to_string();
            let cards = parse_cards(a.get("cartoes"))?;
            let deck = flashcards::deck_create(app.clone(), name, cards)?;
            Ok(ToolOutput::Data(json!({
                "baralho": deck,
                "mensagem": format!(
                    "Baralho \"{}\" criado com {} cartões. Ele aparece na aba Baralhos do app.",
                    deck.name, deck.cards
                ),
            })))
        }
        "adicionar_cartoes" => {
            let id = args::i64(a, "baralho_id")?;
            let cards = parse_cards(a.get("cartoes"))?;
            let sent = cards.len();
            let added = flashcards::deck_add_cards(app.clone(), id, cards)?;
            Ok(ToolOutput::Data(json!({
                "adicionados": added,
                "repetidos_ignorados": sent.saturating_sub(added),
            })))
        }
        "exportar_baralho_csv" => {
            let id = args::i64(a, "baralho_id")?;
            let deck = flashcards::with_decks(app, |d| d.get(id))?;
            let path = flashcards::deck_save_csv(app.clone(), id, CsvOptions::default())?;
            Ok(ToolOutput::Data(json!({
                "arquivo": path,
                "cartoes": deck.cards,
                "como_importar": "No Anki: Arquivo > Importar, escolha o arquivo. As colunas, \
                    o baralho e as etiquetas já vêm configurados no cabeçalho do CSV.",
            })))
        }
        _ => Err(format!("ferramenta desconhecida: {tool}")),
    }
}

/// `["lookups", "errors"]` → fontes. Vazio ou ausente = todas.
fn parse_sources(value: Option<&Value>) -> Result<Vec<Source>, String> {
    let Some(value) = value.filter(|v| !v.is_null()) else {
        return Ok(Vec::new());
    };
    let list = value
        .as_array()
        .ok_or("o campo `fontes` deve ser uma lista")?;
    list.iter()
        .map(|v| {
            let s = v.as_str().unwrap_or_default();
            match Source::parse(s) {
                Source::Manual => Err(format!(
                    "fonte desconhecida: {s} (use lookups, translations, favorites ou errors)"
                )),
                source => Ok(source),
            }
        })
        .collect()
}

fn field(obj: &Map<String, Value>, key: &str, i: usize) -> Result<Option<String>, String> {
    match obj.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let s = s.trim();
            if s.chars().count() > MAX_FIELD {
                return Err(format!(
                    "cartão {}: `{key}` passa de {MAX_FIELD} caracteres",
                    i + 1
                ));
            }
            Ok((!s.is_empty()).then(|| s.to_string()))
        }
        Some(_) => Err(format!("cartão {}: `{key}` deve ser texto", i + 1)),
    }
}

/// Os cartões que o modelo mandou (`frente`, `verso`, `exemplo`, `tags`,
/// e `idioma`/`classe` opcionais).
fn parse_cards(value: Option<&Value>) -> Result<Vec<Card>, String> {
    let list = value
        .and_then(Value::as_array)
        .ok_or("falta o campo `cartoes` (lista de cartões)")?;
    if list.is_empty() {
        return Err("a lista `cartoes` está vazia".into());
    }
    if list.len() > MAX_CARDS {
        return Err(format!(
            "no máximo {MAX_CARDS} cartões por chamada; mande o resto com adicionar_cartoes"
        ));
    }
    list.iter()
        .enumerate()
        .map(|(i, v)| {
            let obj = v
                .as_object()
                .ok_or_else(|| format!("cartão {}: deve ser um objeto", i + 1))?;
            let front = field(obj, "frente", i)?
                .ok_or_else(|| format!("cartão {}: falta a `frente`", i + 1))?;
            let back = field(obj, "verso", i)?
                .ok_or_else(|| format!("cartão {}: falta o `verso`", i + 1))?;
            let tags = match obj.get("tags") {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Array(t)) => t
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|t| t.split_whitespace().collect::<Vec<_>>().join("_"))
                    .filter(|t| !t.is_empty())
                    .collect(),
                Some(_) => return Err(format!("cartão {}: `tags` deve ser uma lista", i + 1)),
            };
            Ok(Card {
                example: field(obj, "exemplo", i)?,
                lang: field(obj, "idioma", i)?,
                pos: field(obj, "classe", i)?,
                tags,
                ..Card::new(front, back)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_from_the_model() {
        let v = json!([
            {"frente": " concerteza ", "verso": "com certeza (locução: duas palavras)",
             "exemplo": "Vou com certeza.", "tags": ["ortografia pt"], "idioma": "pt"},
            {"frente": "went", "verso": "passado de go"}
        ]);
        let cards = parse_cards(Some(&v)).unwrap();
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].front, "concerteza");
        assert_eq!(cards[0].tags, ["ortografia_pt"]);
        assert_eq!(cards[0].lang.as_deref(), Some("pt"));
        assert_eq!(cards[0].source, Source::Manual);
        assert_eq!(cards[1].example, None);
    }

    #[test]
    fn bad_cards_are_explained() {
        assert!(parse_cards(None).is_err());
        assert!(parse_cards(Some(&json!([]))).is_err());
        let e = parse_cards(Some(
            &json!([{"frente": "a", "verso": "b"}, {"frente": "x"}]),
        ))
        .unwrap_err();
        assert_eq!(e, "cartão 2: falta o `verso`");
        let e = parse_cards(Some(&json!([{"frente": "a", "verso": 3}]))).unwrap_err();
        assert!(e.contains("texto"));
    }

    #[test]
    fn sources() {
        assert!(parse_sources(None).unwrap().is_empty());
        assert_eq!(
            parse_sources(Some(&json!(["errors", "lookups"]))).unwrap(),
            [Source::Errors, Source::Lookups]
        );
        assert!(parse_sources(Some(&json!(["manual"]))).is_err());
        assert!(parse_sources(Some(&json!("errors"))).is_err());
    }
}
