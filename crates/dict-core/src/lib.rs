//! Núcleo do dicionário.
//!
//! Na fase 0 este crate define só os tipos e regras que o resto do app já
//! precisa: os idiomas suportados, a normalização do texto consultado e a
//! decisão entre "consultar no dicionário" e "traduzir como frase".
//! O esquema dos pacotes SQLite gerados pelo `builder` fica em [`schema`];
//! a busca nesses pacotes chega na fase 3.

mod language;
mod query;
pub mod schema;

pub use language::{DictionaryPack, Language};
pub use query::{QueryKind, classify, normalize};
pub use schema::lookup_key;
