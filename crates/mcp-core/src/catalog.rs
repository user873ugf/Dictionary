//! As ferramentas que o app oferece pelo MCP.
//!
//! Os nomes ficam em português, como o usuário os vê nos pedidos de
//! permissão do Claude Desktop. As de leitura (`read_only`) aparecem nos
//! dois modos; as que gravam algo só em "leitura e escrita".

use serde_json::{Value, json};

/// Uma ferramenta: nome, descrição para o modelo e esquema dos argumentos.
#[derive(Debug, Clone, PartialEq)]
pub struct Tool {
    pub name: &'static str,
    /// Nome para exibir no cliente.
    pub title: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
    /// Não muda nada no app nem no disco.
    pub read_only: bool,
}

impl Tool {
    /// A definição como o `tools/list` devolve.
    pub fn to_json(&self) -> Value {
        json!({
            "name": self.name,
            "title": self.title,
            "description": self.description,
            "inputSchema": self.input_schema,
            "annotations": {
                "title": self.title,
                "readOnlyHint": self.read_only,
                "destructiveHint": false,
                "idempotentHint": self.read_only,
                "openWorldHint": false,
            },
        })
    }
}

fn schema(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

const SINCE_DAYS: &str = "Só o que aconteceu nos últimos N dias. Sem este campo, tudo.";

fn card_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "frente": {"type": "string", "description": "Frente do cartão (pergunta, palavra ou frase com o erro)."},
            "verso": {"type": "string", "description": "Verso do cartão (resposta, tradução, regra e correção)."},
            "exemplo": {"type": "string", "description": "Frase de exemplo, opcional."},
            "tags": {"type": "array", "items": {"type": "string"}, "description": "Etiquetas para o Anki, sem espaços."},
            "idioma": {"type": "string", "description": "Idioma da frente: \"pt\" ou \"en\". Vira etiqueta no Anki."},
            "classe": {"type": "string", "description": "Classe gramatical (verb, noun...), se for uma palavra."}
        },
        "required": ["frente", "verso"],
        "additionalProperties": false
    })
}

/// Todas as ferramentas, na ordem em que o `tools/list` as devolve.
pub fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "estado_do_app",
            title: "Estado do Dicionário",
            description: "Mostra a versão do app, o modo do MCP (somente leitura ou leitura e escrita), \
                os dicionários e modelos de tradução abertos e se o corretor está pronto. \
                Use quando uma ferramenta falhar ou para saber o que está disponível.",
            input_schema: schema(json!({}), &[]),
            read_only: true,
        },
        Tool {
            name: "buscar_historico",
            title: "Histórico",
            description: "Lista o histórico do usuário: palavras consultadas no dicionário (lookup), \
                traduções (translation) e erros apontados pelo corretor (correction). \
                Cada texto aparece uma vez, o mais recente primeiro, com quantas vezes apareceu (count). \
                Datas em `at` são milissegundos desde 1970 (UTC).",
            input_schema: schema(
                json!({
                    "tipo": {"type": "string", "enum": ["lookup", "translation", "correction"], "description": "Só um tipo de evento."},
                    "filtro": {"type": "string", "description": "Só textos que contenham isto (sem diferenciar maiúsculas)."},
                    "desde_dias": {"type": "integer", "minimum": 1, "description": SINCE_DAYS},
                    "limite": {"type": "integer", "minimum": 1, "maximum": 500, "default": 50}
                }),
                &[],
            ),
            read_only: true,
        },
        Tool {
            name: "estatisticas",
            title: "Estatísticas",
            description: "As Estatísticas do app: totais, palavras mais buscadas (com lema e classe gramatical), \
                traduções mais frequentes, classes gramaticais, erros mais comuns por tipo e a evolução \
                dos erros por dia ou semana.",
            input_schema: schema(
                json!({
                    "desde_dias": {"type": "integer", "minimum": 1, "description": SINCE_DAYS},
                    "limite": {"type": "integer", "minimum": 1, "maximum": 100, "default": 20, "description": "Tamanho das listas de mais frequentes."},
                    "por_semana": {"type": "boolean", "default": false, "description": "Agrupar a evolução dos erros por semana em vez de por dia."}
                }),
                &[],
            ),
            read_only: true,
        },
        Tool {
            name: "erros_do_corretor",
            title: "Erros do corretor",
            description: "Os erros que o corretor apontou nos textos do usuário, agrupados por trecho e regra, \
                os mais frequentes primeiro: o trecho errado, quantas vezes, a categoria \
                (spelling, grammar, punctuation, typography, confused_words, style, other), a regra, \
                a explicação, a correção aceita (se houver), o idioma e a frase mais recente em que apareceu. \
                Bom ponto de partida para criar flashcards dos erros.",
            input_schema: schema(
                json!({
                    "desde_dias": {"type": "integer", "minimum": 1, "description": SINCE_DAYS},
                    "categoria": {"type": "string", "enum": ["spelling", "grammar", "punctuation", "typography", "confused_words", "style", "other"]},
                    "idioma": {"type": "string", "description": "Prefixo do idioma do texto: \"pt\" ou \"en\"."},
                    "limite": {"type": "integer", "minimum": 1, "maximum": 500, "default": 30}
                }),
                &[],
            ),
            read_only: true,
        },
        Tool {
            name: "listar_favoritos",
            title: "Favoritos",
            description: "Palavras e frases que o usuário guardou nos favoritos, as mais recentes primeiro.",
            input_schema: schema(json!({}), &[]),
            read_only: true,
        },
        Tool {
            name: "consultar_verbete",
            title: "Consultar no dicionário",
            description: "Procura uma palavra ou expressão nos dicionários monolíngues (inglês e português, do Wiktionary): \
                classes gramaticais, definições, exemplos, sinônimos, pronúncia (IPA) e flexões \
                (\"went\" leva a \"go\", \"fizeram\" a \"fazer\"). Não grava no histórico.",
            input_schema: schema(
                json!({"palavra": {"type": "string", "description": "Palavra ou expressão curta."}}),
                &["palavra"],
            ),
            read_only: true,
        },
        Tool {
            name: "traduzir_palavra",
            title: "Traduzir palavra",
            description: "Dicionário bilíngue inglês→português: as traduções de uma palavra por classe gramatical, \
                as mais frequentes primeiro, com frases de exemplo. Não grava no histórico.",
            input_schema: schema(
                json!({"palavra": {"type": "string", "description": "Palavra ou expressão em inglês."}}),
                &["palavra"],
            ),
            read_only: true,
        },
        Tool {
            name: "conjugar_verbo",
            title: "Conjugar verbo",
            description: "Todas as formas de um verbo (pelo infinitivo), com as etiquetas de pessoa, número, modo e tempo.",
            input_schema: schema(
                json!({
                    "verbo": {"type": "string", "description": "Infinitivo: \"fazer\", \"go\"."},
                    "idioma": {"type": "string", "enum": ["pt", "en"]}
                }),
                &["verbo", "idioma"],
            ),
            read_only: true,
        },
        Tool {
            name: "traduzir_texto",
            title: "Traduzir texto",
            description: "Traduz uma frase ou texto entre inglês e português com o tradutor offline do app (OPUS-MT). \
                Sem `de`, detecta o idioma. Não grava no histórico.",
            input_schema: schema(
                json!({
                    "texto": {"type": "string"},
                    "de": {"type": "string", "enum": ["pt", "en"], "description": "Idioma do texto; o destino é o outro."}
                }),
                &["texto"],
            ),
            read_only: true,
        },
        Tool {
            name: "corrigir_texto",
            title: "Corrigir texto",
            description: "Verifica ortografia e gramática de um texto em português ou inglês com o corretor offline \
                (LanguageTool), com as opções e o dicionário pessoal do usuário. Devolve cada erro com a posição, \
                a categoria, a explicação e as sugestões. Não grava no histórico.",
            input_schema: schema(
                json!({
                    "texto": {"type": "string"},
                    "idioma": {"type": "string", "description": "\"pt-BR\", \"pt-PT\", \"en-US\", \"en-GB\"... Sem este campo, detecta."}
                }),
                &["texto"],
            ),
            read_only: true,
        },
        Tool {
            name: "gerar_cartoes",
            title: "Gerar cartões do histórico",
            description: "Monta cartões de flashcard a partir do histórico, como o botão Exportar das Estatísticas: \
                palavras buscadas (lookups), traduções (translations), favoritos (favorites) e erros do corretor (errors). \
                Só mostra os cartões, sem salvar. Use para revisar antes de criar um baralho, \
                ou escreva os seus próprios cartões em criar_baralho.",
            input_schema: schema(
                json!({
                    "fontes": {"type": "array", "items": {"type": "string", "enum": ["lookups", "translations", "favorites", "errors"]}, "description": "Padrão: todas."},
                    "desde_dias": {"type": "integer", "minimum": 1, "description": SINCE_DAYS},
                    "minimo_de_vezes": {"type": "integer", "minimum": 1, "default": 1, "description": "Só o que apareceu pelo menos N vezes."},
                    "limite": {"type": "integer", "minimum": 1, "maximum": 1000, "default": 100}
                }),
                &[],
            ),
            read_only: true,
        },
        Tool {
            name: "listar_baralhos",
            title: "Baralhos",
            description: "Os baralhos de flashcards salvos no app, com o id e quantos cartões cada um tem.",
            input_schema: schema(json!({}), &[]),
            read_only: true,
        },
        Tool {
            name: "ver_baralho",
            title: "Ver baralho",
            description: "Os cartões de um baralho salvo no app.",
            input_schema: schema(
                json!({"baralho_id": {"type": "integer", "description": "Id de listar_baralhos."}}),
                &["baralho_id"],
            ),
            read_only: true,
        },
        Tool {
            name: "salvar_favorito",
            title: "Salvar favorito",
            description: "Põe uma palavra ou frase nos favoritos do app, ou a tira com `favorito: false`.",
            input_schema: schema(
                json!({
                    "texto": {"type": "string"},
                    "favorito": {"type": "boolean", "default": true}
                }),
                &["texto"],
            ),
            read_only: false,
        },
        Tool {
            name: "criar_baralho",
            title: "Criar baralho",
            description: "Cria um baralho de flashcards no app com os cartões dados (escritos por você ou vindos de \
                gerar_cartoes). O baralho aparece nas Estatísticas do app e pode ser exportado para o Anki.",
            input_schema: schema(
                json!({
                    "nome": {"type": "string"},
                    "cartoes": {"type": "array", "items": card_schema(), "minItems": 1, "maxItems": 1000}
                }),
                &["nome", "cartoes"],
            ),
            read_only: false,
        },
        Tool {
            name: "adicionar_cartoes",
            title: "Adicionar cartões",
            description: "Acrescenta cartões a um baralho que já existe.",
            input_schema: schema(
                json!({
                    "baralho_id": {"type": "integer"},
                    "cartoes": {"type": "array", "items": card_schema(), "minItems": 1, "maxItems": 1000}
                }),
                &["baralho_id", "cartoes"],
            ),
            read_only: false,
        },
        Tool {
            name: "exportar_baralho_csv",
            title: "Exportar baralho para o Anki",
            description: "Grava um baralho como CSV pronto para importar no Anki (Arquivo > Importar) na pasta \
                Downloads do usuário e devolve o caminho do arquivo.",
            input_schema: schema(
                json!({"baralho_id": {"type": "integer"}}),
                &["baralho_id"],
            ),
            read_only: false,
        },
    ]
}

/// A ferramenta com este nome.
pub fn find(name: &str) -> Option<Tool> {
    tools().into_iter().find(|t| t.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn names_are_unique_and_valid() {
        let tools = tools();
        let names: HashSet<_> = tools.iter().map(|t| t.name).collect();
        assert_eq!(names.len(), tools.len());
        for t in &tools {
            // Regra dos nomes de ferramenta do MCP: 1 a 128 de [A-Za-z0-9_.-].
            assert!(!t.name.is_empty() && t.name.len() <= 128);
            assert!(
                t.name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c)),
                "{}",
                t.name
            );
            assert_eq!(t.input_schema["type"], "object", "{}", t.name);
            for req in t.input_schema["required"].as_array().unwrap() {
                let req = req.as_str().unwrap();
                assert!(
                    t.input_schema["properties"].get(req).is_some(),
                    "{}: {req}",
                    t.name
                );
            }
        }
    }

    #[test]
    fn write_tools_are_the_expected_ones() {
        let writes: Vec<_> = tools()
            .into_iter()
            .filter(|t| !t.read_only)
            .map(|t| t.name)
            .collect();
        assert_eq!(
            writes,
            [
                "salvar_favorito",
                "criar_baralho",
                "adicionar_cartoes",
                "exportar_baralho_csv"
            ]
        );
    }
}
