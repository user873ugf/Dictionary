//! Núcleo do dicionário.
//!
//! Na fase 0 este crate define só os tipos e regras que o resto do app já
//! precisa: os idiomas suportados, a normalização do texto consultado e a
//! decisão entre "consultar no dicionário" e "traduzir como frase".
//! A busca nos pacotes SQLite chega na fase 3.

mod language;
mod query;

pub use language::{DictionaryPack, Language};
pub use query::{QueryKind, classify, normalize};
