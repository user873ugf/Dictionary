//! `builder`: gera os pacotes de dados do dicionário a partir dos dumps do
//! Wiktionary extraídos pelo wiktextract (kaikki.org) e, para o pacote
//! bilíngue, dos corpora paralelos do Tatoeba e do OPUS.
//!
//! O binário (`main.rs`) só lê os argumentos; a lógica fica aqui para os
//! testes usarem.

pub mod bilingual;
pub mod corpus;
pub mod kaikki;
pub mod models;
pub mod pack;
pub mod sources;
pub mod validate;
pub mod wordnet;

use std::path::PathBuf;

/// Pasta `data/` na raiz do repositório (fora do Git).
pub fn default_data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|p| p.join("data"))
        .unwrap_or_else(|| PathBuf::from("data"))
}
