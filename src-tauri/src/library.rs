//! Histórico e favoritos (fase 6).
//!
//! Ficam em `history.json` e `favorites.json` na pasta de dados do app
//! (`%APPDATA%\io.github.user873ugf.dicionario` no Windows). O histórico
//! guarda as últimas consultas, sem repetir: consultar de novo uma palavra a
//! leva para o topo. Palavras iguais com outra caixa ("Go" e "go") contam
//! como a mesma.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::SettingsState;

pub const HISTORY_FILE: &str = "history.json";
pub const FAVORITES_FILE: &str = "favorites.json";

/// Itens guardados no histórico; os mais antigos saem.
pub const HISTORY_LIMIT: usize = 500;

/// Textos maiores que isso (frases longas) são cortados antes de guardar.
pub const MAX_TEXT_CHARS: usize = 300;

/// Evento mandado às janelas quando o histórico ou os favoritos mudam.
pub const CHANGED_EVENT: &str = "library-changed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    /// Palavra ou expressão curta.
    Word,
    /// Frase, que vai para o tradutor.
    Sentence,
}

/// Onde a consulta foi feita.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Popup,
    Main,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryItem {
    pub text: String,
    pub kind: ItemKind,
    pub origin: Origin,
    /// Milissegundos desde 1970 (UTC).
    pub at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Favorite {
    pub text: String,
    pub kind: ItemKind,
    pub added: u64,
}

/// Chave de comparação: espaços colapsados e em minúsculas (igual ao
/// `libraryKey` de `src/lib/format.ts`).
pub fn key(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Limpa o texto para guardar: espaços colapsados e no máximo `MAX_TEXT_CHARS`.
pub fn clean(text: &str) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match joined.char_indices().nth(MAX_TEXT_CHARS) {
        Some((i, _)) => format!("{}…", joined[..i].trim_end()),
        None => joined,
    }
}

pub fn kind_of(text: &str) -> Option<ItemKind> {
    match dict_core::classify(text) {
        dict_core::QueryKind::Empty => None,
        dict_core::QueryKind::Lookup => Some(ItemKind::Word),
        dict_core::QueryKind::Sentence => Some(ItemKind::Sentence),
    }
}

/// Põe o item no topo, tirando a ocorrência anterior, e corta no limite.
pub fn push_history(list: &mut Vec<HistoryItem>, item: HistoryItem, limit: usize) {
    let k = key(&item.text);
    list.retain(|h| key(&h.text) != k);
    list.insert(0, item);
    list.truncate(limit);
}

/// Liga ou desliga um favorito. Devolve se ficou favorito.
pub fn apply_favorite(list: &mut Vec<Favorite>, fav: Favorite, on: bool) -> bool {
    let k = key(&fav.text);
    let pos = list.iter().position(|f| key(&f.text) == k);
    match (pos, on) {
        (None, true) => {
            list.insert(0, fav);
            true
        }
        (Some(i), false) => {
            list.remove(i);
            false
        }
        (Some(_), true) => true,
        (None, false) => false,
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    fs::read_to_string(path)
        .ok()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

/// Grava num arquivo temporário e renomeia, como `Settings::save`.
fn save<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string(value).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    fs::rename(&tmp, path)
}

pub struct LibraryState {
    dir: PathBuf,
    history: Mutex<Vec<HistoryItem>>,
    favorites: Mutex<Vec<Favorite>>,
}

impl LibraryState {
    pub fn open(dir: PathBuf) -> LibraryState {
        LibraryState {
            history: Mutex::new(load(&dir.join(HISTORY_FILE))),
            favorites: Mutex::new(load(&dir.join(FAVORITES_FILE))),
            dir,
        }
    }

    fn save_history(&self, list: &[HistoryItem]) -> Result<(), String> {
        save(&self.dir.join(HISTORY_FILE), &list).map_err(|e| e.to_string())
    }

    fn save_favorites(&self, list: &[Favorite]) -> Result<(), String> {
        save(&self.dir.join(FAVORITES_FILE), &list).map_err(|e| e.to_string())
    }
}

fn changed<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit(CHANGED_EVENT, ());
}

#[tauri::command]
pub fn get_history(app: AppHandle) -> Vec<HistoryItem> {
    app.state::<LibraryState>().history.lock().unwrap().clone()
}

/// Guarda uma consulta, se o histórico estiver ligado nas configurações.
#[tauri::command]
pub fn record_history(app: AppHandle, text: String, origin: Origin) -> Result<(), String> {
    let enabled = app
        .state::<SettingsState>()
        .current
        .lock()
        .unwrap()
        .save_history;
    let Some(kind) = kind_of(&text) else {
        return Ok(());
    };
    if !enabled {
        return Ok(());
    }
    let state = app.state::<LibraryState>();
    let snapshot = {
        let mut list = state.history.lock().unwrap();
        let item = HistoryItem {
            text: clean(&text),
            kind,
            origin,
            at: now_ms(),
        };
        push_history(&mut list, item, HISTORY_LIMIT);
        list.clone()
    };
    changed(&app);
    state.save_history(&snapshot)
}

#[tauri::command]
pub fn remove_history(app: AppHandle, text: String) -> Result<(), String> {
    let state = app.state::<LibraryState>();
    let snapshot = {
        let mut list = state.history.lock().unwrap();
        let k = key(&text);
        list.retain(|h| key(&h.text) != k);
        list.clone()
    };
    changed(&app);
    state.save_history(&snapshot)
}

#[tauri::command]
pub fn clear_history(app: AppHandle) -> Result<(), String> {
    let state = app.state::<LibraryState>();
    state.history.lock().unwrap().clear();
    changed(&app);
    state.save_history(&[])
}

#[tauri::command]
pub fn get_favorites(app: AppHandle) -> Vec<Favorite> {
    app.state::<LibraryState>()
        .favorites
        .lock()
        .unwrap()
        .clone()
}

/// Liga ou desliga um favorito. Devolve se ficou favorito.
#[tauri::command]
pub fn set_favorite(app: AppHandle, text: String, on: bool) -> Result<bool, String> {
    let Some(kind) = kind_of(&text) else {
        return Ok(false);
    };
    let state = app.state::<LibraryState>();
    let (is_on, snapshot) = {
        let mut list = state.favorites.lock().unwrap();
        let fav = Favorite {
            text: clean(&text),
            kind,
            added: now_ms(),
        };
        let is_on = apply_favorite(&mut list, fav, on);
        (is_on, list.clone())
    };
    changed(&app);
    state.save_favorites(&snapshot)?;
    Ok(is_on)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(text: &str, at: u64) -> HistoryItem {
        HistoryItem {
            text: text.into(),
            kind: ItemKind::Word,
            origin: Origin::Popup,
            at,
        }
    }

    fn fav(text: &str) -> Favorite {
        Favorite {
            text: text.into(),
            kind: ItemKind::Word,
            added: 1,
        }
    }

    #[test]
    fn history_moves_repeats_to_the_top() {
        let mut list = Vec::new();
        push_history(&mut list, item("go", 1), 10);
        push_history(&mut list, item("fazer", 2), 10);
        push_history(&mut list, item("Go", 3), 10);
        let texts: Vec<_> = list.iter().map(|h| h.text.as_str()).collect();
        assert_eq!(texts, ["Go", "fazer"]);
        assert_eq!(list[0].at, 3);
    }

    #[test]
    fn history_keeps_only_the_limit() {
        let mut list = Vec::new();
        for i in 0..5 {
            push_history(&mut list, item(&format!("w{i}"), i), 3);
        }
        let texts: Vec<_> = list.iter().map(|h| h.text.as_str()).collect();
        assert_eq!(texts, ["w4", "w3", "w2"]);
    }

    #[test]
    fn favorites_toggle_ignoring_case() {
        let mut list = Vec::new();
        assert!(apply_favorite(&mut list, fav("anything"), true));
        assert!(apply_favorite(&mut list, fav("Anything"), true));
        assert_eq!(list.len(), 1);
        assert!(!apply_favorite(&mut list, fav("ANYTHING "), false));
        assert!(list.is_empty());
        assert!(!apply_favorite(&mut list, fav("nada"), false));
    }

    #[test]
    fn clean_collapses_spaces_and_cuts_long_text() {
        assert_eq!(clean("  by \n and   large "), "by and large");
        let long = "palavra ".repeat(100);
        let cut = clean(&long);
        assert!(cut.ends_with('…'));
        assert!(cut.chars().count() <= MAX_TEXT_CHARS + 1);
        assert_eq!(clean("ação"), "ação");
    }

    #[test]
    fn kinds_follow_the_classifier() {
        assert_eq!(kind_of("went"), Some(ItemKind::Word));
        assert_eq!(
            kind_of("I went home after the party."),
            Some(ItemKind::Sentence)
        );
        assert_eq!(kind_of("   "), None);
    }

    #[test]
    fn files_round_trip_and_survive_corruption() {
        let dir = std::env::temp_dir().join(format!("dicionario-lib-{}", std::process::id()));
        let path = dir.join(HISTORY_FILE);
        let list = vec![item("go", 1), item("fazer", 2)];
        save(&path, &list).unwrap();
        assert_eq!(load::<Vec<HistoryItem>>(&path), list);
        fs::write(&path, "[{ quebrado").unwrap();
        assert!(load::<Vec<HistoryItem>>(&path).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
