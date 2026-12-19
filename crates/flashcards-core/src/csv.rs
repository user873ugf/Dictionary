//! CSV dos flashcards.
//!
//! Com `anki_header`, o arquivo começa com os cabeçalhos do Anki (2.1.54 ou
//! mais novo: `#separator`, `#html`, `#columns`, `#tags column` e, se
//! houver, `#deck`), e o Anki já sabe o separador, as colunas e onde estão
//! as etiquetas. Os campos vão em HTML: quebras de linha viram `<br>` e
//! `<`, `>` e `&` são escapados. Sem o cabeçalho, sai um CSV comum
//! (com a linha de títulos e quebras de linha normais), para outros apps.

use crate::Card;

/// Colunas, na ordem do arquivo.
pub const COLUMNS: [&str; 5] = ["Frente", "Verso", "Exemplo", "Classe", "Etiquetas"];

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CsvOptions {
    /// Cabeçalhos do Anki e campos em HTML.
    #[serde(default = "yes")]
    pub anki_header: bool,
    /// Baralho de destino no Anki (`#deck:`); `::` cria sub-baralhos.
    #[serde(default)]
    pub deck: Option<String>,
}

fn yes() -> bool {
    true
}

impl Default for CsvOptions {
    fn default() -> Self {
        CsvOptions {
            anki_header: true,
            deck: None,
        }
    }
}

/// O CSV dos cartões, em UTF-8 sem BOM (o Anki leria o BOM como parte do
/// primeiro cabeçalho), com fim de linha `\n`.
pub fn to_csv(cards: &[Card], opts: &CsvOptions) -> String {
    let mut out = String::new();
    let html = opts.anki_header;
    if html {
        out.push_str("#separator:Comma\n#html:true\n");
        if let Some(deck) = opts.deck.as_deref().map(one_line).filter(|d| !d.is_empty()) {
            out.push_str(&format!("#deck:{deck}\n"));
        }
        out.push_str(&format!("#columns:{}\n", COLUMNS.join(",")));
        out.push_str(&format!("#tags column:{}\n", COLUMNS.len()));
    } else {
        push_row(&mut out, COLUMNS.iter().map(|c| c.to_string()));
    }
    for c in cards {
        let field = |s: &str| {
            if html {
                to_html(s)
            } else {
                s.trim().to_string()
            }
        };
        let pos = c
            .pos
            .as_deref()
            .map(|p| crate::pos_label(p).to_string())
            .unwrap_or_default();
        push_row(
            &mut out,
            [
                field(&c.front),
                field(&c.back),
                field(c.example.as_deref().unwrap_or("")),
                field(&pos),
                c.all_tags().join(" "),
            ]
            .into_iter(),
        );
    }
    out
}

fn push_row(out: &mut String, fields: impl Iterator<Item = String>) {
    let row: Vec<String> = fields.map(|f| quote(&f)).collect();
    out.push_str(&row.join(","));
    out.push('\n');
}

/// Aspas quando precisa (vírgula, aspas, quebra de linha, ou `#` no começo,
/// que o Anki tomaria por comentário).
fn quote(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) || field.starts_with('#') {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

fn to_html(s: &str) -> String {
    s.trim()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace("\r\n", "\n")
        .replace('\n', "<br>")
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
