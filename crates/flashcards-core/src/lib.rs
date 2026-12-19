//! Flashcards a partir do histórico e das estatísticas.
//!
//! - [`build_cards`]: escolhe os itens do histórico (buscas, traduções,
//!   favoritos, erros do corretor) por período e frequência e monta os
//!   cartões, com o verso vindo do dicionário ([`WordSource`]).
//! - [`to_csv`]: o CSV pronto para importar no Anki (ou em outro app de
//!   flashcards): frente, verso, exemplo, classe gramatical e etiquetas.
//! - [`Decks`]: baralhos guardados dentro do app, num SQLite próprio
//!   (`decks.sqlite`), que limpar o histórico não apaga.
//!
//! Sem Tauri: a interface e o servidor MCP chamam as mesmas funções.

mod csv;
mod decks;
mod words;

use std::collections::HashSet;

use history_core::{ExportFilter, ExportItem, Kind, Store};
use serde::{Deserialize, Serialize};

pub use csv::{CsvOptions, to_csv};
pub use decks::{DeckSummary, Decks, SavedCard};
pub use words::{
    DictWords, NoWords, WordDetails, WordSource, from_bilingual, from_lookup, pos_label,
};

#[derive(Debug)]
pub enum Error {
    History(history_core::Error),
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
    /// Baralho com esse id não existe.
    NoDeck(i64),
    /// Já existe um baralho com esse nome.
    DuplicateName(String),
    /// Nome vazio.
    EmptyName,
}

impl std::error::Error for Error {}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::History(e) => write!(f, "{e}"),
            Error::Sqlite(e) => write!(f, "baralhos (SQLite): {e}"),
            Error::Io(e) => write!(f, "baralhos: {e}"),
            Error::NoDeck(id) => write!(f, "o baralho {id} não existe"),
            Error::DuplicateName(n) => write!(f, "já existe um baralho chamado \"{n}\""),
            Error::EmptyName => write!(f, "o baralho precisa de um nome"),
        }
    }
}

impl From<history_core::Error> for Error {
    fn from(e: history_core::Error) -> Self {
        Error::History(e)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Sqlite(e)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// De onde veio o cartão.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Palavras buscadas no dicionário.
    Lookups,
    /// Traduções (palavras e frases).
    Translations,
    /// Favoritos.
    Favorites,
    /// Erros apontados pelo corretor.
    Errors,
    /// Montado por quem chama (a interface ou uma IA pelo MCP); o
    /// [`build_cards`] ignora.
    #[default]
    Manual,
}

impl Source {
    pub const ALL: [Source; 5] = [
        Source::Lookups,
        Source::Translations,
        Source::Favorites,
        Source::Errors,
        Source::Manual,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Source::Lookups => "lookups",
            Source::Translations => "translations",
            Source::Favorites => "favorites",
            Source::Errors => "errors",
            Source::Manual => "manual",
        }
    }

    pub fn parse(s: &str) -> Source {
        Source::ALL
            .into_iter()
            .find(|k| k.as_str() == s)
            .unwrap_or(Source::Manual)
    }

    /// Etiqueta do Anki (sem espaços nem acentos).
    pub fn tag(self) -> &'static str {
        match self {
            Source::Lookups => "busca",
            Source::Translations => "traducao",
            Source::Favorites => "favorito",
            Source::Errors => "erro",
            Source::Manual => "manual",
        }
    }
}

/// Um flashcard. Só `front` e `back` são obrigatórios ao montar à mão.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Card {
    pub front: String,
    pub back: String,
    #[serde(default)]
    pub example: Option<String>,
    /// Classe gramatical (`verb`, `noun`...), como no dicionário.
    #[serde(default)]
    pub pos: Option<String>,
    /// "pt", "en"...
    #[serde(default)]
    pub lang: Option<String>,
    #[serde(default)]
    pub source: Source,
    /// Vezes que apareceu no histórico no período (0 = manual).
    #[serde(default)]
    pub count: u64,
    /// Etiquetas extras; a fonte e o idioma entram sozinhos no CSV.
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Card {
    pub fn new(front: impl Into<String>, back: impl Into<String>) -> Card {
        Card {
            front: front.into(),
            back: back.into(),
            ..Card::default()
        }
    }

    /// Chave para não repetir o cartão num baralho: a frente normalizada
    /// (erros diferentes no mesmo texto são cartões diferentes).
    pub fn key(&self) -> String {
        let front = history_core::key(&self.front);
        match self.source {
            Source::Errors => format!("{front}\u{1f}{}", history_core::key(&self.back)),
            _ => front,
        }
    }

    /// Etiquetas do CSV: fonte, idioma e as extras, sem espaços.
    pub fn all_tags(&self) -> Vec<String> {
        let mut out = vec!["dicionario".to_string(), self.source.tag().to_string()];
        if let Some(lang) = &self.lang {
            let code = lang.split(['-', '_']).next().unwrap_or(lang).to_lowercase();
            if !code.is_empty() {
                out.push(code);
            }
        }
        for t in &self.tags {
            let t: String = t.split_whitespace().collect::<Vec<_>>().join("_");
            if !t.is_empty() && !out.contains(&t) {
                out.push(t);
            }
        }
        out
    }
}

/// Um favorito (o app guarda em `favorites.json`; quem chama passa a lista).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FavoriteItem {
    pub text: String,
    /// Quando entrou nos favoritos (ms).
    pub added: u64,
}

/// O que exportar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportQuery {
    /// Fontes, na ordem em que os cartões aparecem. Vazio = buscas,
    /// traduções, favoritos e erros.
    #[serde(default)]
    pub sources: Vec<Source>,
    /// Só a partir daqui (ms); `None` = desde o começo.
    #[serde(default)]
    pub since: Option<u64>,
    /// Só antes daqui (ms); `None` = até agora.
    #[serde(default)]
    pub until: Option<u64>,
    /// Ocorrências mínimas no período (favoritos não contam).
    #[serde(default = "default_min_count")]
    pub min_count: u64,
    /// Cartões no máximo, somando as fontes.
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_min_count() -> u64 {
    1
}
fn default_limit() -> usize {
    500
}

impl Default for ExportQuery {
    fn default() -> Self {
        ExportQuery {
            sources: Vec::new(),
            since: None,
            until: None,
            min_count: default_min_count(),
            limit: default_limit(),
        }
    }
}

/// Os cartões montados e quantos itens ficaram de fora por não ter verso
/// (palavra sem verbete, frase sem tradução guardada).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CardSet {
    pub cards: Vec<Card>,
    pub skipped: usize,
}

/// Monta os cartões do histórico. Uma palavra que aparece em mais de uma
/// fonte (buscada e favorita, por exemplo) vira um cartão só, com as
/// etiquetas das duas.
pub fn build_cards(
    store: &Store,
    favorites: &[FavoriteItem],
    words: &dyn WordSource,
    q: &ExportQuery,
) -> Result<CardSet> {
    let sources: Vec<Source> = if q.sources.is_empty() {
        vec![
            Source::Lookups,
            Source::Translations,
            Source::Favorites,
            Source::Errors,
        ]
    } else {
        q.sources.clone()
    };
    let mut set = CardSet::default();
    let mut seen: HashSet<Source> = HashSet::new();
    for source in sources {
        if source == Source::Manual || !seen.insert(source) {
            continue;
        }
        let room = q.limit.saturating_sub(set.cards.len());
        if room == 0 {
            break;
        }
        match source {
            Source::Favorites => {
                for fav in favorites
                    .iter()
                    .filter(|f| q.since.is_none_or(|s| f.added >= s))
                    .filter(|f| q.until.is_none_or(|u| f.added < u))
                {
                    let item = ExportItem {
                        kind: Kind::Lookup,
                        text: fav.text.clone(),
                        count: 1,
                        is_word: dict_core::classify(&fav.text) == dict_core::QueryKind::Lookup,
                        at: fav.added,
                        lang: None,
                        target_lang: None,
                        result: None,
                        lemma: None,
                        pos: None,
                        category: None,
                        rule: None,
                        message: None,
                        context: None,
                    };
                    let item = if item.is_word {
                        item
                    } else {
                        ExportItem {
                            result: store.latest_translation(&fav.text)?,
                            ..item
                        }
                    };
                    push(&mut set, card_for(&item, Source::Favorites, words), q.limit);
                }
            }
            _ => {
                let kind = match source {
                    Source::Lookups => Kind::Lookup,
                    Source::Translations => Kind::Translation,
                    _ => Kind::Correction,
                };
                // Pede a mais: itens sem verso ou repetidos saem depois.
                let items = store.export_items(&ExportFilter {
                    kind,
                    since: q.since,
                    until: q.until,
                    min_count: q.min_count,
                    limit: room.saturating_mul(2).max(room + 50),
                })?;
                for item in &items {
                    push(&mut set, card_for(item, source, words), q.limit);
                }
            }
        }
    }
    Ok(set)
}

/// Junta o cartão ao conjunto, ou soma as etiquetas ao que já tem a mesma frente.
fn push(set: &mut CardSet, card: Option<Card>, limit: usize) {
    let Some(card) = card else {
        set.skipped += 1;
        return;
    };
    let key = card.key();
    if let Some(old) = set.cards.iter_mut().find(|c| c.key() == key) {
        let tag = card.source.tag().to_string();
        if old.source != card.source && !old.tags.contains(&tag) {
            old.tags.push(tag);
        }
        old.count = old.count.max(card.count);
        return;
    }
    if set.cards.len() < limit {
        set.cards.push(card);
    }
}

/// Um item do histórico vira cartão; `None` se não há o que pôr no verso.
pub fn card_for(item: &ExportItem, source: Source, words: &dyn WordSource) -> Option<Card> {
    let base = Card {
        front: item.text.clone(),
        source,
        count: item.count,
        lang: item.lang.as_deref().map(short_lang),
        ..Card::default()
    };
    if item.kind == Kind::Correction {
        return Some(error_card(item, base));
    }
    if item.is_word {
        if let Some(d) = words.word(&item.text, item.lang.as_deref()) {
            let mut back = d.meaning.join("\n");
            if let Some(lemma) = &d.lemma {
                back = format!("({lemma})\n{back}");
            }
            return Some(Card {
                back,
                example: d.example,
                pos: d.pos.or_else(|| item.pos.clone()),
                lang: d.lang.or(base.lang.clone()),
                ..base
            });
        }
    }
    let result = item
        .result
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())?;
    Some(Card {
        back: result.to_string(),
        pos: item.pos.clone(),
        ..base
    })
}

/// Erro do corretor: frente = trecho errado, verso = correção e regra,
/// exemplo = a frase em que apareceu.
fn error_card(item: &ExportItem, base: Card) -> Card {
    let mut back = Vec::new();
    if let Some(fix) = item.result.as_deref().filter(|r| !r.trim().is_empty()) {
        back.push(format!("✔ {}", fix.trim()));
    }
    if let Some(msg) = item.message.as_deref().filter(|m| !m.trim().is_empty()) {
        back.push(msg.trim().to_string());
    }
    if back.is_empty() {
        back.push(format!(
            "Erro de {}",
            category_label(item.category.as_deref())
        ));
    }
    let mut tags = Vec::new();
    if let Some(cat) = &item.category {
        tags.push(cat.clone());
    }
    Card {
        back: back.join("\n"),
        example: item
            .context
            .clone()
            .filter(|c| !c.trim().is_empty() && *c != item.text),
        tags,
        ..base
    }
}

/// Nome da categoria do corretor, como o `errorCategoryLabel` da interface.
pub fn category_label(category: Option<&str>) -> &'static str {
    match category.unwrap_or("other") {
        "spelling" => "ortografia",
        "grammar" => "gramática",
        "punctuation" => "pontuação",
        "typography" => "tipografia",
        "confused_words" => "palavras confundidas",
        "style" => "estilo",
        _ => "outro tipo",
    }
}

/// "pt-BR" → "pt".
fn short_lang(lang: &str) -> String {
    lang.split(['-', '_']).next().unwrap_or(lang).to_lowercase()
}

#[cfg(test)]
mod tests;
