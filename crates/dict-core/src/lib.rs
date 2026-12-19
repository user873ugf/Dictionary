//! Núcleo do dicionário.
//!
//! - [`language`](Language) e [`query`](classify): idiomas suportados,
//!   normalização do texto consultado e a decisão entre "consultar no
//!   dicionário" e "traduzir como frase".
//! - [`schema`]: o esquema dos pacotes SQLite gerados pelo `builder`.
//! - [`Dictionary`] e [`Library`]: a busca nesses pacotes (fase 3): verbete
//!   exato, flexão para lema ("went" → "go"), autocompletar e correção de
//!   erros de digitação pelo índice [`WordIndex`] (`fst`) e busca de texto
//!   completo nas definições (FTS5).
//! - [`Bilingual`]: o dicionário bilíngue (`en-pt.sqlite`, fase 4), com as
//!   traduções por classe gramatical, as mais frequentes primeiro, e
//!   exemplos bilíngues.

mod bilingual;
mod dictionary;
mod fold;
pub mod index;
mod language;
pub mod model;
mod query;
pub mod schema;

pub use bilingual::Bilingual;
pub use dictionary::{Dictionary, Library, PackError};
pub use fold::{edit_distance, fold};
pub use index::{Suggestion, WordIndex};
pub use language::{DictionaryPack, Language};
pub use model::{
    BilingualEntry, BilingualResult, Completion, Conjugation, Entry, Inflection, LookupResult,
    Match, SynonymGroup, TextHit, VerbForm, WordTranslation,
};
pub use query::{QueryKind, classify, normalize};
pub use schema::lookup_key;

/// Erros da busca.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("erro no SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("erro no índice de palavras: {0}")]
    Index(#[from] fst::Error),
    #[error("erro de arquivo: {0}")]
    Io(#[from] std::io::Error),
    #[error("pacote incompatível: {0}")]
    Incompatible(String),
}

pub type Result<T> = std::result::Result<T, Error>;
