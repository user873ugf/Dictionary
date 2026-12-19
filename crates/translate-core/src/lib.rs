//! Tradução offline (fase 5).
//!
//! - [`Translator`]: a interface de qualquer motor.
//! - [`OpusMt`] (feature `ct2`, ligada por padrão): os modelos OPUS-MT
//!   EN↔PT em int8 rodando na CPU pelo CTranslate2 (`ct2rs`).
//! - [`detect`]: decide se o texto está em português ou inglês, para
//!   escolher o sentido da tradução.
//! - [`segment`]: divide o texto em frases e remonta a tradução com as
//!   mesmas quebras de linha.

pub mod detect;
#[cfg(feature = "ct2")]
mod opus;
pub mod segment;

#[cfg(feature = "ct2")]
pub use opus::{LoadError, MODELS_DIR, ModelInfo, OpusModel, OpusMt, PAIRS, model_path};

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

    /// O par no sentido contrário.
    pub const fn reversed(self) -> Self {
        LanguagePair {
            source: self.target,
            target: self.source,
        }
    }

    /// Sentido da tradução de `text`: um texto que já está em `target`
    /// (o idioma de destino das configurações) vai para `other`; qualquer
    /// outro, inclusive quando não dá para detectar, vai para `target`.
    pub fn for_text(text: &str, target: Language, other: Language) -> Self {
        match detect::detect(text) {
            Some(lang) if lang == target => LanguagePair::new(target, other),
            _ => LanguagePair::new(other, target),
        }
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
    /// Erro do CTranslate2 ou do tokenizador.
    Engine(String),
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
            TranslateError::Engine(e) => write!(f, "erro do tradutor: {e}"),
        }
    }
}

impl std::error::Error for TranslateError {}

/// Qualquer motor de tradução (OPUS-MT, NLLB...).
pub trait Translator: Send + Sync {
    fn translate(&self, text: &str, pair: LanguagePair) -> Result<String, TranslateError>;
}

/// Motor sem modelo nenhum: sempre responde que não há modelo (usado nos
/// testes e quando o crate é compilado sem a feature `ct2`).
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
    fn direction_follows_detected_language() {
        use Language::{En, Pt};
        assert_eq!(
            LanguagePair::for_text("I went home.", Pt, En),
            LanguagePair::new(En, Pt)
        );
        assert_eq!(
            LanguagePair::for_text("Eles fizeram tudo.", Pt, En),
            LanguagePair::new(Pt, En)
        );
        // Sem pistas: traduz para o idioma de destino.
        assert_eq!(
            LanguagePair::for_text("OK", Pt, En),
            LanguagePair::new(En, Pt)
        );
        assert_eq!(
            LanguagePair::new(En, Pt).reversed(),
            LanguagePair::new(Pt, En)
        );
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
