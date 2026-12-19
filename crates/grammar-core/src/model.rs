//! Resposta do LanguageTool (`/v2/check`) convertida para o formato do app.

use serde::{Deserialize, Serialize};

/// Tipo de erro, como o app agrupa, colore e filtra.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    /// Palavra escrita errado ("umm", "dont").
    Spelling,
    /// Concordância, regência, crase, conjugação, artigos.
    Grammar,
    /// Vírgulas e outros sinais.
    Punctuation,
    /// Espaços, aspas, travessão, maiúsculas.
    Typography,
    /// Palavras que se confundem ("mas/mais", "there/their").
    ConfusedWords,
    /// Repetição, redundância, clareza.
    Style,
    Other,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Category::Spelling,
        Category::Grammar,
        Category::Punctuation,
        Category::Typography,
        Category::ConfusedWords,
        Category::Style,
        Category::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Category::Spelling => "spelling",
            Category::Grammar => "grammar",
            Category::Punctuation => "punctuation",
            Category::Typography => "typography",
            Category::ConfusedWords => "confused_words",
            Category::Style => "style",
            Category::Other => "other",
        }
    }

    /// Converte a categoria e o `issueType` de uma regra do LanguageTool.
    /// A categoria vale primeiro; o `issueType` decide as categorias
    /// genéricas (`MISC`) e as que o app não conhece.
    pub fn from_languagetool(category_id: &str, issue_type: &str) -> Category {
        match category_id {
            "TYPOS" => return Category::Spelling,
            "CONFUSED_WORDS" | "SEMANTICS" | "FALSE_FRIENDS" => return Category::ConfusedWords,
            "PUNCTUATION" => return Category::Punctuation,
            "TYPOGRAPHY" | "CASING" => return Category::Typography,
            "STYLE" | "CLARITY" | "REDUNDANCY" | "REPETITIONS" | "REPETITIONS_STYLE"
            | "PLAIN_ENGLISH" | "REGIONALISMS" | "COLLOQUIALISMS" | "WIKIPEDIA"
            | "GENDER_NEUTRALITY" | "TEXT_ANALYSIS" | "CREATIVE_WRITING" => {
                return Category::Style;
            }
            "GRAMMAR" | "COMPOUNDING" | "COLLOCATIONS" => return Category::Grammar,
            _ => {}
        }
        if category_id == "MISC" {
            // "a apple", "the the": artigos e palavras repetidas.
            return match issue_type {
                "duplication" | "style" => Category::Style,
                _ => Category::Grammar,
            };
        }
        match issue_type {
            "misspelling" => Category::Spelling,
            "grammar" => Category::Grammar,
            "typographical" | "whitespace" => Category::Typography,
            "style" | "duplication" | "register" | "locale-violation" | "inconsistency" => {
                Category::Style
            }
            _ => Category::Other,
        }
    }
}

/// Um erro encontrado no texto.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Issue {
    /// Início do trecho, em unidades UTF-16 (como as strings do JavaScript
    /// e o próprio LanguageTool contam).
    pub offset: usize,
    /// Tamanho do trecho, em unidades UTF-16.
    pub length: usize,
    /// O trecho marcado.
    pub error: String,
    /// Explicação ("Substitua por “ao”.").
    pub message: String,
    /// Resumo curto, quando a regra tem ("Erro de crase").
    pub short_message: Option<String>,
    /// Sugestões, a melhor primeiro.
    pub replacements: Vec<String>,
    pub category: Category,
    /// Nome da categoria no idioma do texto ("Tipografia").
    pub category_name: String,
    pub rule_id: String,
    /// Descrição da regra.
    pub rule: String,
    /// `misspelling`, `grammar`, `style`… (do LanguageTool).
    pub issue_type: String,
    /// Frase onde o erro está.
    pub sentence: String,
    /// Links com explicações (Wikipédia, blog do LanguageTool).
    pub urls: Vec<String>,
    /// Variante em que o trecho foi verificado ("pt-BR"). Num texto com
    /// vários idiomas, cada frase tem o seu.
    pub language: String,
}

/// Resultado de uma verificação.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CheckResult {
    /// Código da variante usada ("pt-BR", "en-US").
    pub language: String,
    /// Nome em inglês, como o LanguageTool devolve ("Portuguese (Brazil)").
    pub language_name: String,
    /// O idioma foi detectado (e não escolhido pelo usuário).
    pub detected: bool,
    pub issues: Vec<Issue>,
    /// O LanguageTool parou antes do fim (texto grande demais ou tempo).
    pub incomplete: bool,
    /// Idioma de cada frase, quando o app detectou frase por frase (vazio
    /// quando o idioma foi escolhido).
    pub spans: Vec<crate::multi::LangSpan>,
}

/// Sugestões guardadas por erro; o LanguageTool às vezes manda dezenas.
pub const MAX_REPLACEMENTS: usize = 8;

// --- Formato do LanguageTool -------------------------------------------

#[derive(Debug, Deserialize)]
struct LtResponse {
    language: LtLanguage,
    #[serde(default)]
    matches: Vec<LtMatch>,
    #[serde(default)]
    warnings: Option<LtWarnings>,
}

#[derive(Debug, Deserialize)]
struct LtWarnings {
    #[serde(rename = "incompleteResults", default)]
    incomplete_results: bool,
}

#[derive(Debug, Deserialize)]
struct LtLanguage {
    name: String,
    code: String,
}

#[derive(Debug, Deserialize)]
struct LtMatch {
    message: String,
    #[serde(rename = "shortMessage", default)]
    short_message: Option<String>,
    #[serde(default)]
    replacements: Vec<LtValue>,
    offset: usize,
    length: usize,
    #[serde(default)]
    sentence: String,
    rule: LtRule,
}

#[derive(Debug, Deserialize)]
struct LtValue {
    value: String,
}

#[derive(Debug, Deserialize)]
struct LtRule {
    id: String,
    #[serde(default)]
    description: String,
    #[serde(rename = "issueType", default)]
    issue_type: String,
    #[serde(default)]
    urls: Vec<LtValue>,
    category: LtCategory,
}

#[derive(Debug, Deserialize)]
struct LtCategory {
    id: String,
    #[serde(default)]
    name: String,
}

/// Trecho de `text` entre as posições UTF-16 `start` e `start + len`.
pub fn slice_utf16(text: &str, start: usize, len: usize) -> String {
    let mut pos = 0;
    let mut out = String::new();
    for ch in text.chars() {
        if pos >= start + len {
            break;
        }
        if pos >= start {
            out.push(ch);
        }
        pos += ch.len_utf16();
    }
    out
}

/// Lê a resposta JSON do `/v2/check`. `requested` é o idioma pedido
/// (`None` ou `"auto"` quando o LanguageTool detectou).
pub fn parse_check(json: &str, text: &str, requested: Option<&str>) -> Result<CheckResult, String> {
    let r: LtResponse = serde_json::from_str(json)
        .map_err(|e| format!("resposta inesperada do LanguageTool: {e}"))?;
    let language = r.language.code;
    let issues = r
        .matches
        .into_iter()
        .map(|m| {
            let category = Category::from_languagetool(&m.rule.category.id, &m.rule.issue_type);
            Issue {
                error: slice_utf16(text, m.offset, m.length),
                offset: m.offset,
                length: m.length,
                message: m.message,
                short_message: m.short_message.filter(|s| !s.is_empty()),
                replacements: m
                    .replacements
                    .into_iter()
                    .map(|v| v.value)
                    .take(MAX_REPLACEMENTS)
                    .collect(),
                category,
                category_name: m.rule.category.name,
                rule_id: m.rule.id,
                rule: m.rule.description,
                issue_type: m.rule.issue_type,
                sentence: m.sentence,
                urls: m.rule.urls.into_iter().map(|v| v.value).collect(),
                language: language.clone(),
            }
        })
        .collect();
    Ok(CheckResult {
        language,
        language_name: r.language.name,
        detected: matches!(requested, None | Some("auto")),
        issues,
        incomplete: r.warnings.is_some_and(|w| w.incomplete_results),
        spans: Vec::new(),
    })
}

/// Um idioma que o servidor conhece.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageInfo {
    pub name: String,
    /// Código curto ("pt").
    pub code: String,
    /// Variante ("pt-BR").
    #[serde(rename(deserialize = "longCode"))]
    pub long_code: String,
}

pub fn parse_languages(json: &str) -> Result<Vec<LanguageInfo>, String> {
    let mut list: Vec<LanguageInfo> = serde_json::from_str(json)
        .map_err(|e| format!("resposta inesperada do LanguageTool: {e}"))?;
    list.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PT_TEXT: &str =
        "Eu fui no mercado ontem , mais não comprei nada.Ele vão a escola. Isso é umm teste";
    const EN_TEXT: &str =
        "Their is a apple on the table , and i dont know who's it is. 😀 He go to school everyday.";

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(name),
        )
        .unwrap()
    }

    #[test]
    fn parses_portuguese_check() {
        let r = parse_check(&fixture("check-pt.json"), PT_TEXT, None).unwrap();
        assert_eq!(r.language, "pt-BR");
        assert!(r.detected);
        assert!(!r.incomplete);
        let summary: Vec<_> = r
            .issues
            .iter()
            .map(|i| (i.error.as_str(), i.category))
            .collect();
        assert_eq!(
            summary,
            [
                ("no", Category::Grammar),
                ("ontem ,", Category::Typography),
                ("mais", Category::Grammar),
                ("Ele", Category::Typography),
                ("vão a", Category::Grammar),
                ("umm", Category::Spelling),
            ]
        );
        let crase = &r.issues[4];
        assert_eq!(crase.replacements, ["vão à"]);
        assert_eq!(crase.short_message.as_deref(), Some("Erro de crase"));
        assert_eq!(crase.urls, ["https://pt.wikipedia.org/wiki/Crase"]);
        assert_eq!(r.issues[0].short_message, None);
    }

    #[test]
    fn offsets_count_utf16_units_like_javascript() {
        let r = parse_check(&fixture("check-en.json"), EN_TEXT, Some("en-US")).unwrap();
        assert!(!r.detected);
        let he_go = r
            .issues
            .iter()
            .find(|i| i.rule_id == "HE_VERB_AGR")
            .unwrap();
        // O emoji conta como 2 unidades UTF-16.
        assert_eq!(he_go.error, "go");
        let everyday = r
            .issues
            .iter()
            .find(|i| i.rule_id == "EVERYDAY_EVERY_DAY")
            .unwrap();
        assert_eq!(everyday.error, "everyday");
        assert_eq!(everyday.category, Category::ConfusedWords);
        let their = &r.issues[0];
        assert_eq!(
            (their.error.as_str(), their.category),
            ("Their", Category::ConfusedWords)
        );
    }

    #[test]
    fn categories_cover_languagetool_ids() {
        use Category::*;
        let cases = [
            ("TYPOS", "misspelling", Spelling),
            ("PUNCTUATION", "uncategorized", Punctuation),
            ("CASING", "grammar", Typography),
            ("CLARITY", "style", Style),
            ("REPETITIONS", "duplication", Style),
            ("REDUNDANCY", "style", Style),
            ("MISC", "duplication", Style),
            ("MISC", "misspelling", Grammar),
            ("MISC", "uncategorized", Grammar),
            ("NOVA_CATEGORIA", "grammar", Grammar),
            ("NOVA_CATEGORIA", "uncategorized", Other),
        ];
        for (id, issue, want) in cases {
            assert_eq!(Category::from_languagetool(id, issue), want, "{id}/{issue}");
        }
    }

    #[test]
    fn slices_by_utf16() {
        assert_eq!(slice_utf16("ação 😀 ok", 5, 2), "😀");
        assert_eq!(slice_utf16("ação 😀 ok", 8, 2), "ok");
        assert_eq!(slice_utf16("abc", 2, 10), "c");
    }

    #[test]
    fn parses_languages_sorted() {
        let json = r#"[{"name":"Portuguese (Brazil)","code":"pt","longCode":"pt-BR"},{"name":"English (US)","code":"en","longCode":"en-US"}]"#;
        let list = parse_languages(json).unwrap();
        assert_eq!(list[0].long_code, "en-US");
        assert_eq!(list[1].name, "Portuguese (Brazil)");
    }
}
