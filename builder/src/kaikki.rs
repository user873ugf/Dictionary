//! Formato JSONL do wiktextract (kaikki.org): um objeto por linha, um por
//! palavra + classe gramatical.
//!
//! As edições inglesa e portuguesa do Wiktionary geram objetos parecidos, mas
//! não iguais (por exemplo `etymology_text` × `etymology_texts`, sinônimos na
//! acepção × no verbete). Os tipos abaixo aceitam as duas e ignoram campos
//! desconhecidos; tudo é opcional para uma mudança no formato não derrubar a
//! geração inteira.

use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub word: String,
    pub lang_code: String,
    pub pos: String,
    pub pos_title: Option<String>,
    /// Edição inglesa.
    pub etymology_text: Option<String>,
    /// Edição portuguesa.
    pub etymology_texts: Vec<String>,
    pub senses: Vec<Sense>,
    pub forms: Vec<Form>,
    pub sounds: Vec<Sound>,
    pub translations: Vec<Translation>,
    pub synonyms: Vec<Related>,
    pub antonyms: Vec<Related>,
    pub tags: Vec<String>,
    pub raw_tags: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Sense {
    pub glosses: Vec<String>,
    pub tags: Vec<String>,
    pub raw_tags: Vec<String>,
    pub examples: Vec<Example>,
    pub form_of: Vec<WordRef>,
    pub synonyms: Vec<Related>,
    pub antonyms: Vec<Related>,
    /// A edição inglesa às vezes põe as traduções dentro da acepção.
    pub translations: Vec<Translation>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Example {
    pub text: String,
    pub translation: Option<String>,
    /// Tradução inglesa de exemplos em outros idiomas (edição inglesa).
    pub english: Option<String>,
    #[serde(rename = "ref")]
    pub reference: Option<String>,
    /// `"example"` (frase de uso) ou `"quotation"` (citação de livro).
    #[serde(rename = "type")]
    pub kind: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct WordRef {
    pub word: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Form {
    pub form: String,
    pub tags: Vec<String>,
    pub raw_tags: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Sound {
    pub ipa: Option<String>,
    pub ogg_url: Option<String>,
    pub mp3_url: Option<String>,
    pub tags: Vec<String>,
    pub raw_tags: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Translation {
    pub lang_code: Option<String>,
    /// Nome antigo de `lang_code` em alguns dumps.
    pub code: Option<String>,
    pub word: Option<String>,
    pub sense: Option<String>,
    /// Número da acepção (a partir de 1), quando a edição informa.
    pub sense_index: Option<Value>,
    pub tags: Vec<String>,
    pub raw_tags: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Related {
    pub word: String,
    pub sense_index: Option<Value>,
    pub tags: Vec<String>,
    pub raw_tags: Vec<String>,
}

impl Entry {
    pub fn etymology(&self) -> Option<String> {
        match &self.etymology_text {
            Some(t) if !t.trim().is_empty() => Some(t.trim().to_string()),
            _ if !self.etymology_texts.is_empty() => Some(self.etymology_texts.join("\n")),
            _ => None,
        }
    }
}

impl Sense {
    /// A definição a mostrar. Em acepções aninhadas a edição inglesa repete
    /// a definição-mãe antes ("To move...:", "To move through space"), então
    /// a última é a mais específica.
    pub fn gloss(&self) -> Option<&str> {
        self.glosses
            .iter()
            .rev()
            .map(|g| g.trim())
            .find(|g| !g.is_empty())
    }

    pub fn is_form_of(&self) -> bool {
        self.form_of.iter().any(|f| !f.word.trim().is_empty())
    }
}

impl Translation {
    pub fn lang(&self) -> Option<&str> {
        self.lang_code.as_deref().or(self.code.as_deref())
    }
}

/// Converte `sense_index` (número ou texto, a partir de 1) em posição
/// a partir de 0.
pub fn sense_position(index: &Option<Value>) -> Option<usize> {
    let n = match index.as_ref()? {
        Value::Number(n) => n.as_u64()?,
        Value::String(s) => s.trim().parse().ok()?,
        _ => return None,
    };
    usize::try_from(n).ok()?.checked_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_english_edition_entry() {
        let line = r#"{"word":"went","lang_code":"en","pos":"verb","senses":[{"glosses":["simple past of go"],"tags":["form-of","past"],"form_of":[{"word":"go"}]}],"sounds":[{"tags":["UK"],"ipa":"/wɛnt/"}],"etymology_text":"From wend.","unknown_field":{"x":1}}"#;
        let e: Entry = serde_json::from_str(line).unwrap();
        assert_eq!(e.word, "went");
        assert!(e.senses[0].is_form_of());
        assert_eq!(e.etymology().as_deref(), Some("From wend."));
    }

    #[test]
    fn parses_portuguese_edition_entry() {
        let line = r#"{"word":"casa","lang_code":"pt","pos":"noun","senses":[{"glosses":["construção que serve de moradia"]}],"translations":[{"lang_code":"en","word":"house","sense_index":1}],"etymology_texts":["Do latim casa."]}"#;
        let e: Entry = serde_json::from_str(line).unwrap();
        assert_eq!(e.translations[0].lang(), Some("en"));
        assert_eq!(sense_position(&e.translations[0].sense_index), Some(0));
        assert_eq!(e.etymology().as_deref(), Some("Do latim casa."));
    }

    #[test]
    fn nested_gloss_uses_the_most_specific() {
        let s = Sense {
            glosses: vec!["To move:".into(), "To move through space.".into()],
            ..Default::default()
        };
        assert_eq!(s.gloss(), Some("To move through space."));
    }

    #[test]
    fn sense_index_accepts_numbers_and_strings() {
        assert_eq!(sense_position(&Some(Value::from(2))), Some(1));
        assert_eq!(sense_position(&Some(Value::from("3"))), Some(2));
        assert_eq!(sense_position(&Some(Value::from(0))), None);
        assert_eq!(sense_position(&None), None);
    }
}
