//! Flashcards: exportação das Estatísticas (CSV para o Anki ou outro app).
//!
//! A lógica fica no crate `flashcards-core`; aqui só se junta o histórico,
//! os favoritos e o dicionário do app. O CSV é salvo na pasta Downloads,
//! como a tradução da aba Traduzir. Os cartões não ficam guardados no app.
//!
//! Outros módulos (o servidor MCP) chamam [`export`] e [`save_csv`]; a
//! interface, os comandos abaixo.

use std::path::PathBuf;

pub use flashcards_core::{Card, CardSet, CsvOptions, ExportQuery, FavoriteItem};
use flashcards_core::{DictWords, build_cards, to_csv};
use tauri::{AppHandle, Manager};

use crate::library::LibraryState;

/// Monta os cartões do histórico (espera o dicionário abrir).
pub async fn export(app: &AppHandle, query: ExportQuery) -> Result<CardSet, String> {
    let handle = app.clone();
    crate::dictionary::with_packs(app.clone(), move |library, bilingual| {
        let lib = handle.state::<LibraryState>();
        let favorites: Vec<FavoriteItem> = lib
            .favorites()
            .into_iter()
            .map(|f| FavoriteItem {
                text: f.text,
                added: f.added,
            })
            .collect();
        let words = DictWords { library, bilingual };
        lib.with_store(|store| {
            build_cards(store, &favorites, &words, &query)
                .map_err(|flashcards_core::Error::History(h)| h)
        })
    })
    .await
}

/// "Inglês::Verbos" → "Inglês__Verbos.csv".
fn csv_name(name: &str) -> String {
    let clean: String = name
        .trim()
        .chars()
        .map(|c| {
            if r#"<>:"/\|?*"#.contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim_matches(['.', ' ']);
    let stem = if clean.is_empty() {
        "flashcards"
    } else {
        clean
    };
    let stem = stem.strip_suffix(".csv").unwrap_or(stem);
    format!("{stem}.csv")
}

/// Grava o CSV na pasta Downloads sem sobrescrever ("x.csv", "x (2).csv"...)
/// e devolve o caminho.
pub fn save_csv(app: &AppHandle, name: &str, csv: &str) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().document_dir())
        .map_err(|e| format!("não achei a pasta Downloads: {e}"))?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = crate::documents::free_path(&dir, &csv_name(name));
    std::fs::write(&path, csv).map_err(|e| format!("não consegui salvar: {e}"))?;
    Ok(path)
}

#[tauri::command]
pub async fn flashcards_preview(app: AppHandle, query: ExportQuery) -> Result<CardSet, String> {
    export(&app, query).await
}

/// Salva cartões (os escolhidos na prévia) como CSV. Devolve o caminho.
#[tauri::command]
pub fn flashcards_save_csv(
    app: AppHandle,
    name: String,
    cards: Vec<Card>,
    options: CsvOptions,
) -> Result<String, String> {
    let path = save_csv(&app, &name, &to_csv(&cards, &options))?;
    Ok(path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_names_are_safe() {
        assert_eq!(csv_name("Inglês::Verbos"), "Inglês__Verbos.csv");
        assert_eq!(csv_name("erros.csv"), "erros.csv");
        assert_eq!(csv_name("  ..  "), "flashcards.csv");
        assert_eq!(csv_name("a/b?"), "a_b_.csv");
    }
}
