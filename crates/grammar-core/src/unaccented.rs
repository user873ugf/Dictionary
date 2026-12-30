//! Palavras sem cedilha ou til que o LanguageTool aceita porque também existem
//! assim ("faco", "forca", "calca"), mas que quase sempre são um esquecimento.
//! Só entram aqui as que são raras na forma sem acento: "secretaria" e "maca",
//! por exemplo, ficam de fora.

use crate::model::{Category, CheckResult, Issue};

const RULE: &str = "DICIONARIO_SEM_ACENTO";

const WORDS: &[(&str, &str)] = &[
    ("braco", "braço"),
    ("bracos", "braços"),
    ("caca", "caça"),
    ("cacas", "caças"),
    ("calca", "calça"),
    ("calcas", "calças"),
    ("faco", "faço"),
    ("forca", "força"),
    ("forcas", "forças"),
    ("gracas", "graças"),
    ("moca", "moça"),
    ("mocas", "moças"),
    ("tao", "tão"),
    ("traco", "traço"),
    ("tracos", "traços"),
];

/// Acrescenta os erros dessas palavras a `result`, que verificou `text` em
/// português. Não repete um trecho já marcado.
pub fn add_unaccented(
    mut result: CheckResult,
    text: &str,
    disabled_rules: &[String],
) -> CheckResult {
    if !result.language.starts_with("pt") || disabled_rules.iter().any(|r| r == RULE) {
        return result;
    }
    let mut offset = 0;
    for piece in text.split_inclusive(|c: char| !c.is_alphanumeric()) {
        let word = piece.trim_end_matches(|c: char| !c.is_alphanumeric());
        let length = word.encode_utf16().count();
        let start = offset;
        offset += piece.encode_utf16().count();
        let Some(right) = correction(word) else {
            continue;
        };
        let marked = result
            .issues
            .iter()
            .any(|i| i.offset < start + length && start < i.offset + i.length);
        if !marked {
            result
                .issues
                .push(issue(start, word, right, &result.language));
        }
    }
    result.issues.sort_by_key(|i| i.offset);
    result
}

/// "Faco" vira "Faço". Só em minúsculas ou com a primeira letra maiúscula: tudo
/// em maiúsculas pode ser uma sigla.
fn correction(word: &str) -> Option<String> {
    let lower = word.to_lowercase();
    let (_, right) = WORDS.iter().find(|(wrong, _)| *wrong == lower)?;
    if word == lower {
        return Some(right.to_string());
    }
    let first = word.chars().next()?;
    let rest_is_lower = word.chars().skip(1).all(char::is_lowercase);
    rest_is_lower.then(|| {
        let tail: String = right.chars().skip(1).collect();
        format!("{first}{tail}")
    })
}

fn issue(offset: usize, word: &str, right: String, language: &str) -> Issue {
    Issue {
        offset,
        length: word.encode_utf16().count(),
        error: word.to_string(),
        message: format!("Parece faltar o acento ou o cedilha: “{right}”."),
        short_message: None,
        replacements: vec![right],
        category: Category::Spelling,
        category_name: "Ortografia".into(),
        rule_id: RULE.into(),
        rule: "Palavra sem acento ou cedilha que também existe com outro sentido".into(),
        issue_type: "misspelling".into(),
        sentence: String::new(),
        urls: vec![],
        language: language.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(language: &str) -> CheckResult {
        CheckResult {
            language: language.into(),
            language_name: String::new(),
            detected: false,
            issues: vec![],
            incomplete: false,
            spans: vec![],
        }
    }

    #[test]
    fn marks_the_forgotten_cedilla() {
        let text = "😀 tudo que eu faco. Gracas a isso, FORCA!";
        let found = add_unaccented(result("pt-BR"), text, &[]);
        let list: Vec<_> = found
            .issues
            .iter()
            .map(|i| (i.offset, i.length, i.replacements[0].as_str()))
            .collect();
        assert_eq!(list, [(15, 4, "faço"), (21, 6, "Graças")]);
    }

    #[test]
    fn respects_the_language_the_rules_and_the_other_marks() {
        let text = "eu faco";
        assert!(add_unaccented(result("it"), text, &[]).issues.is_empty());
        let off = [RULE.to_string()];
        assert!(
            add_unaccented(result("pt-BR"), text, &off)
                .issues
                .is_empty()
        );
        let once = add_unaccented(result("pt-BR"), text, &[]);
        assert_eq!(add_unaccented(once.clone(), text, &[]), once);
    }
}
