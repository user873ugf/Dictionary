//! Tradução offline.
//!
//! Fase 0: só a interface pública. A implementação com `ct2rs` e os modelos
//! OPUS-MT chega na fase 5, sem mudar quem chama [`Translator`].

use dict_core::Language;
use std::fmt;

/// Par de idiomas de uma tradução.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LanguagePair {
    pub source: Language,
    pub target: Language,
}

impl LanguagePair {
    pub const fn new(source: Language, target: Language) -> Self {
        LanguagePair { source, target }
    }

    /// Nome da pasta do modelo, por exemplo `opus-mt-en-pt`.
    pub fn model_dir(self) -> String {
        format!("opus-mt-{}-{}", self.source.code(), self.target.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TranslateError {
    /// O modelo deste par ainda não foi baixado ou não existe.
    ModelUnavailable(LanguagePair),
    SameLanguage,
}

impl fmt::Display for TranslateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TranslateError::ModelUnavailable(p) => write!(
                f,
                "modelo de tradução {}→{} não disponível",
                p.source.code(),
                p.target.code()
            ),
            TranslateError::SameLanguage => write!(f, "idioma de origem e destino são iguais"),
        }
    }
}

impl std::error::Error for TranslateError {}

/// Qualquer motor de tradução (OPUS-MT, NLLB...).
pub trait Translator {
    fn translate(&self, text: &str, pair: LanguagePair) -> Result<String, TranslateError>;
}

/// Motor provisório, usado até a fase 5: sempre responde que não há modelo.
#[derive(Debug, Default)]
pub struct UnavailableTranslator;

impl Translator for UnavailableTranslator {
    fn translate(&self, _text: &str, pair: LanguagePair) -> Result<String, TranslateError> {
        if pair.source == pair.target {
            return Err(TranslateError::SameLanguage);
        }
        Err(TranslateError::ModelUnavailable(pair))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_dir_name() {
        let pair = LanguagePair::new(Language::En, Language::Pt);
        assert_eq!(pair.model_dir(), "opus-mt-en-pt");
    }

    #[test]
    fn placeholder_reports_missing_model() {
        let t = UnavailableTranslator;
        let pair = LanguagePair::new(Language::En, Language::Pt);
        assert_eq!(
            t.translate("hello", pair),
            Err(TranslateError::ModelUnavailable(pair))
        );
        let same = LanguagePair::new(Language::Pt, Language::Pt);
        assert_eq!(t.translate("olá", same), Err(TranslateError::SameLanguage));
    }
}
