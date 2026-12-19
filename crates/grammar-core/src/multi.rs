//! Verificação de textos com mais de um idioma.
//!
//! O LanguageTool corrige um texto inteiro num idioma só: numa mensagem com
//! uma frase em português e outra em inglês, ele marcaria a frase inglesa
//! inteira como erro. Aqui o texto é dividido em frases, cada uma recebe um
//! idioma ([`lang_detect::Detector::spans`]) e os trechos seguidos do mesmo
//! idioma vão ao LanguageTool separados. Frases sem idioma claro não são
//! verificadas. Depois, [`without_foreign_words`] tira os "erros de
//! ortografia" que são palavras de outro idioma ligado ("deploy" num texto em
//! português).

use lang_detect::{Basis, Detector, Lang, Options};
use serde::Serialize;

use crate::model::{Category, CheckResult, slice_utf16};

/// Idioma de uma frase, como a interface mostra.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LangSpan {
    /// Início, em unidades UTF-16.
    pub offset: usize,
    /// Tamanho, em unidades UTF-16.
    pub length: usize,
    /// Variante usada ("pt-BR"); `None`: a frase não foi verificada.
    pub language: Option<String>,
    pub basis: Basis,
    /// Confiança do detector no idioma mais provável (0 a 1).
    pub confidence: f64,
}

/// Verifica o texto frase por frase. `variant` dá a variante do
/// LanguageTool de cada idioma ("pt" → "pt-BR") e `check` verifica um
/// trecho numa variante.
pub fn check_by_sentence(
    text: &str,
    detector: &Detector,
    options: &Options,
    variant: impl Fn(Lang) -> String,
    mut check: impl FnMut(&str, &str) -> Result<CheckResult, String>,
) -> Result<CheckResult, String> {
    let spans = detector.spans(text, options);
    let runs = lang_detect::runs(&spans);
    let mut issues = Vec::new();
    let mut incomplete = false;
    // Variante com mais texto verificado: o "idioma do texto" na interface.
    let mut sizes: Vec<(Lang, usize, String)> = Vec::new();
    for run in &runs {
        let code = variant(run.language);
        let part = slice_utf16(text, run.offset, run.length);
        let result = check(&part, &code)?;
        incomplete |= result.incomplete;
        match sizes.iter_mut().find(|(l, _, _)| *l == run.language) {
            Some(entry) => entry.1 += run.length,
            None => sizes.push((run.language, run.length, result.language_name.clone())),
        }
        issues.extend(result.issues.into_iter().map(|mut issue| {
            issue.offset += run.offset;
            issue
        }));
    }
    let main = sizes.iter().max_by_key(|(_, size, _)| *size);
    let (language, language_name) = match main {
        Some((lang, _, name)) => (variant(*lang), name.clone()),
        None => (
            detector
                .languages()
                .first()
                .map(|l| variant(*l))
                .unwrap_or_default(),
            String::new(),
        ),
    };
    Ok(CheckResult {
        language,
        language_name,
        detected: true,
        issues,
        incomplete,
        spans: spans
            .into_iter()
            .filter(|s| s.words > 0)
            .map(|s| LangSpan {
                offset: s.offset,
                length: s.length,
                language: s.language.map(&variant),
                basis: s.basis,
                confidence: s.confidence,
            })
            .collect(),
    })
}

/// Tira os erros de ortografia de palavras soltas que `is_foreign` diz serem
/// de outro idioma. `is_foreign` recebe a palavra e o idioma em que ela foi
/// verificada.
pub fn without_foreign_words(
    mut result: CheckResult,
    is_foreign: impl Fn(&str, Lang) -> bool,
) -> CheckResult {
    result.issues.retain(|issue| {
        if issue.category != Category::Spelling {
            return true;
        }
        let word = issue.error.trim();
        if word.is_empty() || word.contains(char::is_whitespace) {
            return true;
        }
        match Lang::from_code(&issue.language) {
            Some(lang) => !is_foreign(word, lang),
            None => true,
        }
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Issue;

    fn issue(offset: usize, error: &str, category: Category, language: &str) -> Issue {
        Issue {
            offset,
            length: error.encode_utf16().count(),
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
            language: language.into(),
        }
    }

    fn variant(lang: Lang) -> String {
        match lang {
            Lang::Pt => "pt-BR".into(),
            Lang::En => "en-US".into(),
            other => other.code().into(),
        }
    }

    /// Verificador falso: marca a primeira palavra de cada trecho e anota o
    /// que recebeu.
    fn fake(
        calls: &std::cell::RefCell<Vec<(String, String)>>,
    ) -> impl FnMut(&str, &str) -> Result<CheckResult, String> + '_ {
        move |part: &str, code: &str| {
            calls
                .borrow_mut()
                .push((part.to_string(), code.to_string()));
            let first = part.split_whitespace().next().unwrap_or("");
            Ok(CheckResult {
                language: code.into(),
                language_name: format!("nome {code}"),
                detected: false,
                issues: vec![issue(0, first, Category::Grammar, code)],
                incomplete: false,
                spans: vec![],
            })
        }
    }

    #[test]
    fn each_language_goes_separately_and_offsets_are_shifted() {
        let text = "😀 Ontem eu fui ao mercado com a minha mãe. I really enjoyed the movie we watched last night.";
        let detector = Detector::new(&[Lang::Pt, Lang::En]);
        let calls = Default::default();
        let r =
            check_by_sentence(text, &detector, &Options::default(), variant, fake(&calls)).unwrap();
        let calls = calls.into_inner();
        assert_eq!(calls.len(), 2, "{calls:?}");
        assert_eq!(calls[0].1, "pt-BR");
        assert!(calls[0].0.starts_with("😀 Ontem"));
        assert_eq!(
            calls[1],
            (
                "I really enjoyed the movie we watched last night.".into(),
                "en-US".into()
            )
        );
        assert!(r.detected);
        // As posições voltam a ser do texto inteiro.
        for i in &r.issues {
            assert_eq!(slice_utf16(text, i.offset, i.length), i.error);
        }
        assert_eq!(r.issues[1].language, "en-US");
        assert_eq!(r.spans.len(), 2);
        assert_eq!(r.spans[1].language.as_deref(), Some("en-US"));
        assert_eq!(r.spans[1].basis, Basis::Detected);
    }

    #[test]
    fn sentences_without_a_language_are_not_checked() {
        let detector = Detector::new(&[Lang::Pt, Lang::En]);
        let calls = Default::default();
        let r = check_by_sentence(
            "Eu foi",
            &detector,
            &Options::default(),
            variant,
            fake(&calls),
        )
        .unwrap();
        assert!(calls.into_inner().is_empty());
        assert!(r.issues.is_empty());
        assert_eq!(r.language, "pt-BR");
        assert_eq!(r.spans[0].language, None);
        assert_eq!(r.spans[0].basis, Basis::TooShort);
    }

    #[test]
    fn foreign_spelling_errors_are_dropped() {
        let result = CheckResult {
            language: "pt-BR".into(),
            language_name: String::new(),
            detected: true,
            incomplete: false,
            spans: vec![],
            issues: vec![
                issue(0, "deploy", Category::Spelling, "pt-BR"),
                issue(10, "deploy", Category::Grammar, "pt-BR"),
                issue(20, "umm", Category::Spelling, "pt-BR"),
                issue(30, "feed back", Category::Spelling, "pt-BR"),
                issue(40, "deploy", Category::Spelling, "xx"),
            ],
        };
        let left = without_foreign_words(result, |word, lang| {
            assert_eq!(lang, Lang::Pt);
            word == "deploy" || word == "feed back"
        });
        let kept: Vec<_> = left.issues.iter().map(|i| i.offset).collect();
        assert_eq!(kept, [10, 20, 30, 40]);
    }
}
