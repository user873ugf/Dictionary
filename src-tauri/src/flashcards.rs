//! Flashcards: exportação das Estatísticas e baralhos guardados no app.
//!
//! A lógica fica no crate `flashcards-core`; aqui só se junta o histórico,
//! os favoritos e o dicionário do app. Os baralhos ficam em `decks.sqlite`
//! na pasta de dados (limpar o histórico não os apaga) e o CSV é salvo na
//! pasta Downloads, como a tradução da aba Traduzir.
//!
//! Outros módulos (o servidor MCP) chamam [`export`], [`with_decks`] e
//! [`save_csv`]; a interface, os comandos abaixo.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub use flashcards_core::{
    Card, CardSet, CsvOptions, DeckSummary, Decks, ExportQuery, FavoriteItem, SavedCard,
};
use flashcards_core::{DictWords, build_cards, to_csv};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::library::{LibraryState, now_ms};

pub const DECKS_DB: &str = "decks.sqlite";

/// Evento mandado às janelas quando um baralho muda.
pub const CHANGED_EVENT: &str = "decks-changed";

pub struct FlashcardsState {
    /// `Err` se o banco não abriu; o resto do app segue.
    decks: Mutex<Result<Decks, String>>,
}

impl FlashcardsState {
    pub fn open(dir: &Path) -> FlashcardsState {
        let decks = Decks::open(&dir.join(DECKS_DB)).map_err(|e| e.to_string());
        if let Err(e) = &decks {
            eprintln!("baralhos: {e}");
        }
        FlashcardsState {
            decks: Mutex::new(decks),
        }
    }
}

fn changed<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit(CHANGED_EVENT, ());
}

/// Roda `f` com os baralhos abertos.
pub fn with_decks<T>(
    app: &AppHandle,
    f: impl FnOnce(&Decks) -> flashcards_core::Result<T>,
) -> Result<T, String> {
    let state = app.state::<FlashcardsState>();
    let guard = state.decks.lock().unwrap();
    let decks = guard.as_ref().map_err(Clone::clone)?;
    f(decks).map_err(|e| e.to_string())
}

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
            build_cards(store, &favorites, &words, &query).map_err(|e| match e {
                flashcards_core::Error::History(h) => h,
                other => history_core::Error::Io(std::io::Error::other(other.to_string())),
            })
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

#[tauri::command]
pub fn decks_list(app: AppHandle) -> Result<Vec<DeckSummary>, String> {
    with_decks(&app, |d| d.list())
}

#[tauri::command]
pub fn deck_create(app: AppHandle, name: String, cards: Vec<Card>) -> Result<DeckSummary, String> {
    let deck = with_decks(&app, |d| d.create(&name, &cards, now_ms()))?;
    changed(&app);
    Ok(deck)
}

/// Junta cartões a um baralho. Devolve quantos entraram.
#[tauri::command]
pub fn deck_add_cards(app: AppHandle, deck_id: i64, cards: Vec<Card>) -> Result<usize, String> {
    let n = with_decks(&app, |d| d.add_cards(deck_id, &cards, now_ms()))?;
    changed(&app);
    Ok(n)
}

#[tauri::command]
pub fn deck_cards(app: AppHandle, deck_id: i64) -> Result<Vec<SavedCard>, String> {
    with_decks(&app, |d| d.cards(deck_id))
}

#[tauri::command]
pub fn deck_rename(app: AppHandle, deck_id: i64, name: String) -> Result<DeckSummary, String> {
    let deck = with_decks(&app, |d| d.rename(deck_id, &name, now_ms()))?;
    changed(&app);
    Ok(deck)
}

#[tauri::command]
pub fn deck_delete(app: AppHandle, deck_id: i64) -> Result<bool, String> {
    let ok = with_decks(&app, |d| d.delete(deck_id))?;
    changed(&app);
    Ok(ok)
}

#[tauri::command]
pub fn deck_update_card(app: AppHandle, card_id: i64, card: Card) -> Result<bool, String> {
    let ok = with_decks(&app, |d| d.update_card(card_id, &card, now_ms()))?;
    changed(&app);
    Ok(ok)
}

#[tauri::command]
pub fn deck_remove_card(app: AppHandle, card_id: i64) -> Result<bool, String> {
    let ok = with_decks(&app, |d| d.remove_card(card_id, now_ms()))?;
    changed(&app);
    Ok(ok)
}

/// Salva um baralho como CSV na pasta Downloads. Devolve o caminho.
#[tauri::command]
pub fn deck_save_csv(app: AppHandle, deck_id: i64, options: CsvOptions) -> Result<String, String> {
    let (name, csv) = with_decks(&app, |d| {
        Ok((d.get(deck_id)?.name, d.deck_csv(deck_id, &options)?))
    })?;
    Ok(save_csv(&app, &name, &csv)?.display().to_string())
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
