//! Histórico, estatísticas e favoritos.
//!
//! O histórico fica em `history.sqlite` na pasta de dados do app
//! (`%APPDATA%\io.github.user873ugf.dicionario` no Windows), pelo crate
//! `history-core`: buscas no dicionário, traduções (popup, busca, aba
//! Traduzir) e erros do corretor, um evento por linha, para as Estatísticas.
//! O `history.json` da fase 6 é importado na primeira vez e renomeado para
//! `history.json.importado`. Os favoritos continuam em `favorites.json`.
//!
//! Outros módulos gravam pelo [`record`], [`record_correction`] e
//! [`set_correction_replacement`]; a interface, pelos comandos de mesmo nome.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use history_core::Store;
pub use history_core::{HistoryItem, Kind, NewEvent, Origin, Stats, StatsQuery};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::SettingsState;

pub const HISTORY_DB: &str = "history.sqlite";
pub const LEGACY_HISTORY_FILE: &str = "history.json";
pub const FAVORITES_FILE: &str = "favorites.json";

/// Itens devolvidos pela lista do Histórico.
pub const HISTORY_LIMIT: usize = 500;

/// Evento mandado às janelas quando o histórico ou os favoritos mudam.
pub const CHANGED_EVENT: &str = "library-changed";

/// Palavra ou frase (favoritos).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    /// Palavra ou expressão curta.
    Word,
    /// Frase, que vai para o tradutor.
    Sentence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Favorite {
    pub text: String,
    pub kind: ItemKind,
    pub added: u64,
}

pub use history_core::{clean, key};

pub fn kind_of(text: &str) -> Option<ItemKind> {
    match dict_core::classify(text) {
        dict_core::QueryKind::Empty => None,
        dict_core::QueryKind::Lookup => Some(ItemKind::Word),
        dict_core::QueryKind::Sentence => Some(ItemKind::Sentence),
    }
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

pub(crate) fn now_ms() -> u64 {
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

/// Abre o banco e importa o `history.json` antigo, se houver.
fn open_store(dir: &Path) -> Result<Store, String> {
    let store = Store::open(&dir.join(HISTORY_DB)).map_err(|e| e.to_string())?;
    let legacy = dir.join(LEGACY_HISTORY_FILE);
    if let Ok(json) = fs::read_to_string(&legacy) {
        store.import_legacy_json(&json).map_err(|e| e.to_string())?;
        let _ = fs::rename(&legacy, legacy.with_extension("json.importado"));
    }
    Ok(store)
}

pub struct LibraryState {
    dir: PathBuf,
    /// `Err` se o banco não abriu; o app segue sem histórico.
    store: Mutex<Result<Store, String>>,
    favorites: Mutex<Vec<Favorite>>,
}

impl LibraryState {
    pub fn open(dir: PathBuf) -> LibraryState {
        let store = open_store(&dir);
        if let Err(e) = &store {
            eprintln!("histórico: {e}");
        }
        LibraryState {
            store: Mutex::new(store),
            favorites: Mutex::new(load(&dir.join(FAVORITES_FILE))),
            dir,
        }
    }

    pub(crate) fn with_store<T>(
        &self,
        f: impl FnOnce(&Store) -> history_core::Result<T>,
    ) -> Result<T, String> {
        let guard = self.store.lock().unwrap();
        let store = guard.as_ref().map_err(Clone::clone)?;
        f(store).map_err(|e| e.to_string())
    }

    pub(crate) fn favorites(&self) -> Vec<Favorite> {
        self.favorites.lock().unwrap().clone()
    }

    fn save_favorites(&self, list: &[Favorite]) -> Result<(), String> {
        save(&self.dir.join(FAVORITES_FILE), &list).map_err(|e| e.to_string())
    }
}

/// Roda `f` no banco do histórico (para o servidor MCP).
pub fn with_store<T>(
    app: &AppHandle,
    f: impl FnOnce(&Store) -> history_core::Result<T>,
) -> Result<T, String> {
    app.state::<LibraryState>().with_store(f)
}

fn changed<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit(CHANGED_EVENT, ());
}

fn history_enabled(app: &AppHandle) -> bool {
    app.state::<SettingsState>()
        .current
        .lock()
        .unwrap()
        .save_history
}

/// Grava um evento, se o histórico estiver ligado. Devolve o id da linha
/// (`None` se desligado ou texto vazio). Palavras ganham lema e classe
/// gramatical em seguida, numa tarefa que consulta o dicionário.
pub fn record(app: &AppHandle, event: NewEvent) -> Result<Option<i64>, String> {
    if !history_enabled(app) {
        return Ok(None);
    }
    let state = app.state::<LibraryState>();
    let id = state.with_store(|s| s.record(&event, now_ms()))?;
    changed(app);
    if let Some(id) = id
        && event.is_word
        && event.kind != Kind::Correction
    {
        let app = app.clone();
        let text = event.text.clone();
        tauri::async_runtime::spawn(async move {
            if let Some(info) = crate::dictionary::word_info(app.clone(), text).await {
                let state = app.state::<LibraryState>();
                if state.with_store(|s| s.set_word_info(id, &info)).is_ok() {
                    changed(&app);
                }
            }
        });
    }
    Ok(id)
}

/// Completa, depois que o dicionário abre, as palavras que ficaram sem
/// classe gramatical (o histórico importado da fase 6, por exemplo).
pub fn start_backfill(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<LibraryState>();
        let Ok(missing) = state.with_store(|s| s.words_missing_info(5_000)) else {
            return;
        };
        if missing.is_empty() {
            return;
        }
        for (id, text) in missing {
            let Some(info) = crate::dictionary::word_info(app.clone(), text).await else {
                return; // sem pacotes: tenta de novo na próxima vez
            };
            let _ = state.with_store(|s| s.set_word_info(id, &info));
        }
        changed(&app);
    });
}

/// Erro achado pelo corretor (aba Corrigir ou atalho).
#[derive(Debug, Clone, Deserialize)]
pub struct NewCorrection {
    /// "pt-BR", "en-US"...
    pub language: String,
    /// spelling, grammar, punctuation, typography, confused_words, style, other.
    pub category: String,
    pub rule_id: String,
    /// Descrição da regra.
    pub rule: String,
    /// Trecho marcado.
    pub error: String,
    /// Frase em que o erro apareceu.
    pub context: String,
    /// Sugestão aceita, se houver.
    pub replacement: Option<String>,
    pub origin: Origin,
}

pub fn record_correction(app: &AppHandle, c: NewCorrection) -> Result<Option<i64>, String> {
    let mut event = NewEvent::new(Kind::Correction, c.origin, c.error);
    event.is_word = false;
    event.lang = Some(c.language);
    event.category = Some(c.category);
    event.rule = Some(c.rule_id);
    event.message = Some(c.rule);
    event.context = Some(c.context);
    event.result = c.replacement;
    record(app, event)
}

/// Marca a sugestão aceita (ou `None` para desfazer) num erro já gravado.
pub fn set_correction_replacement(
    app: &AppHandle,
    id: i64,
    replacement: Option<String>,
) -> Result<(), String> {
    let state = app.state::<LibraryState>();
    state.with_store(|s| s.set_result(id, replacement.as_deref()))?;
    changed(app);
    Ok(())
}

/// Tradução feita na aba Traduzir (texto ou arquivo).
#[derive(Debug, Clone, Deserialize)]
pub struct NewTranslation {
    pub text: String,
    pub result: Option<String>,
    pub source: Option<String>,
    pub target: Option<String>,
    pub origin: Origin,
}

#[tauri::command]
pub fn get_history(
    app: AppHandle,
    kind: Option<Kind>,
    filter: Option<String>,
) -> Result<Vec<HistoryItem>, String> {
    app.state::<LibraryState>()
        .with_store(|s| s.list(kind, filter.as_deref().unwrap_or(""), HISTORY_LIMIT))
}

/// Guarda uma consulta do popup ou da busca: `kind` diz se foi no
/// dicionário ou na tradução (palavra no dicionário bilíngue ou frase).
#[tauri::command]
pub fn record_history(
    app: AppHandle,
    text: String,
    origin: Origin,
    kind: Option<Kind>,
) -> Result<Option<i64>, String> {
    let Some(item) = kind_of(&text) else {
        return Ok(None);
    };
    let is_word = item == ItemKind::Word;
    let kind = match kind {
        Some(Kind::Lookup) if is_word => Kind::Lookup,
        None if is_word => Kind::Lookup,
        _ => Kind::Translation,
    };
    let mut event = NewEvent::new(kind, origin, text);
    event.is_word = is_word;
    record(&app, event)
}

#[tauri::command]
pub fn record_translation(
    app: AppHandle,
    translation: NewTranslation,
) -> Result<Option<i64>, String> {
    let is_word = kind_of(&translation.text) == Some(ItemKind::Word);
    let mut event = NewEvent::new(Kind::Translation, translation.origin, translation.text);
    event.is_word = is_word;
    event.result = translation.result;
    event.lang = translation.source;
    event.target_lang = translation.target;
    record(&app, event)
}

/// Comandos com o mesmo nome das funções de Rust acima.
pub mod commands {
    use super::*;

    #[tauri::command]
    pub fn record_correction(
        app: AppHandle,
        correction: NewCorrection,
    ) -> Result<Option<i64>, String> {
        super::record_correction(&app, correction)
    }

    #[tauri::command]
    pub fn set_correction_replacement(
        app: AppHandle,
        id: i64,
        replacement: Option<String>,
    ) -> Result<(), String> {
        super::set_correction_replacement(&app, id, replacement)
    }
}

/// Tira um texto do histórico (de um tipo, ou de todos).
#[tauri::command]
pub fn remove_history(app: AppHandle, text: String, kind: Option<Kind>) -> Result<(), String> {
    app.state::<LibraryState>()
        .with_store(|s| s.remove(kind, &text))?;
    changed(&app);
    Ok(())
}

/// Apaga o histórico de um tipo, ou tudo (e as estatísticas junto).
#[tauri::command]
pub fn clear_history(app: AppHandle, kind: Option<Kind>) -> Result<(), String> {
    app.state::<LibraryState>().with_store(|s| s.clear(kind))?;
    changed(&app);
    Ok(())
}

#[tauri::command]
pub fn get_stats(app: AppHandle, query: StatsQuery) -> Result<Stats, String> {
    app.state::<LibraryState>().with_store(|s| s.stats(&query))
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

    fn fav(text: &str) -> Favorite {
        Favorite {
            text: text.into(),
            kind: ItemKind::Word,
            added: 1,
        }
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
    fn kinds_follow_the_classifier() {
        assert_eq!(kind_of("went"), Some(ItemKind::Word));
        assert_eq!(
            kind_of("I went home after the party."),
            Some(ItemKind::Sentence)
        );
        assert_eq!(kind_of("   "), None);
    }

    #[test]
    fn favorites_file_round_trips_and_survives_corruption() {
        let dir = std::env::temp_dir().join(format!("dicionario-lib-{}", std::process::id()));
        let path = dir.join(FAVORITES_FILE);
        let list = vec![fav("go"), fav("fazer")];
        save(&path, &list).unwrap();
        assert_eq!(load::<Vec<Favorite>>(&path), list);
        fs::write(&path, "[{ quebrado").unwrap();
        assert!(load::<Vec<Favorite>>(&path).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn opening_imports_and_renames_the_old_history() {
        let dir = std::env::temp_dir().join(format!("dicionario-hist-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(LEGACY_HISTORY_FILE),
            r#"[{"text":"went","kind":"word","origin":"popup","at":10}]"#,
        )
        .unwrap();
        let store = open_store(&dir).unwrap();
        assert_eq!(store.count().unwrap(), 1);
        assert!(!dir.join(LEGACY_HISTORY_FILE).exists());
        assert!(dir.join("history.json.importado").exists());
        drop(store);
        let _ = fs::remove_dir_all(&dir);
    }
}
