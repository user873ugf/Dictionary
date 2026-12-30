//! Corretor de texto offline (função 3).
//!
//! Usa o [LanguageTool](https://languagetool.org/) (LGPL 2.1), que roda como
//! um servidor local em Java: [`install`] baixa o pacote (LanguageTool e um
//! Java próprio), [`server`] abre o processo e conversa com ele e [`model`]
//! converte a resposta para o formato do app, com os erros separados por
//! tipo ([`Category`]). [`multi`] verifica um texto com vários idiomas
//! frase por frase, cada uma no idioma dela.

pub mod install;
pub mod model;
pub mod multi;
pub mod server;
pub mod unaccented;

pub use install::{Install, InstallOptions, Progress, Step, find_install};
pub use model::{Category, CheckResult, Issue, LanguageInfo};
pub use multi::{LangSpan, check_by_sentence, without_foreign_words};
pub use server::{CheckRequest, Server};
pub use unaccented::add_unaccented;

/// Chave de comparação do dicionário pessoal: sem espaços nas pontas e em
/// minúsculas.
pub fn word_key(word: &str) -> String {
    word.trim().to_lowercase()
}

/// Tira os erros de ortografia de palavras do dicionário pessoal
/// (`words` já passadas por [`word_key`]).
pub fn without_personal_words(
    mut result: CheckResult,
    words: &std::collections::HashSet<String>,
) -> CheckResult {
    if !words.is_empty() {
        result
            .issues
            .retain(|i| i.category != Category::Spelling || !words.contains(&word_key(&i.error)));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(error: &str, category: Category) -> Issue {
        Issue {
            offset: 0,
            length: error.len(),
            error: error.into(),
            message: String::new(),
            short_message: None,
            replacements: vec![],
            category,
            category_name: String::new(),
            rule_id: "R".into(),
            rule: String::new(),
            issue_type: String::new(),
            sentence: String::new(),
            urls: vec![],
            language: "pt-BR".into(),
        }
    }

    #[test]
    fn personal_words_hide_only_spelling_issues() {
        let result = CheckResult {
            language: "pt-BR".into(),
            language_name: String::new(),
            detected: true,
            incomplete: false,
            spans: vec![],
            issues: vec![
                issue("Tauri", Category::Spelling),
                issue("tauri", Category::Grammar),
                issue("umm", Category::Spelling),
            ],
        };
        let words = ["tauri".to_string()].into_iter().collect();
        let left = without_personal_words(result, &words);
        let errors: Vec<_> = left.issues.iter().map(|i| i.error.as_str()).collect();
        assert_eq!(errors, ["tauri", "umm"]);
    }
}
