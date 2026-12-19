//! Baralhos guardados dentro do app (`decks.sqlite`).

use std::fs;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::{Card, CsvOptions, Error, Result, Source, to_csv};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS decks (
    id      INTEGER PRIMARY KEY,
    name    TEXT    NOT NULL UNIQUE COLLATE NOCASE,
    created INTEGER NOT NULL,       -- ms desde 1970 (UTC)
    updated INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS cards (
    id      INTEGER PRIMARY KEY,
    deck_id INTEGER NOT NULL REFERENCES decks(id) ON DELETE CASCADE,
    key     TEXT    NOT NULL,       -- Card::key, para não repetir
    front   TEXT    NOT NULL,
    back    TEXT    NOT NULL,
    example TEXT,
    pos     TEXT,
    lang    TEXT,
    source  TEXT    NOT NULL,
    count   INTEGER NOT NULL DEFAULT 0,
    tags    TEXT    NOT NULL DEFAULT '',  -- separadas por espaço
    created INTEGER NOT NULL,
    UNIQUE (deck_id, key)
);
";

/// Versão do esquema (`PRAGMA user_version`).
pub const SCHEMA_VERSION: i64 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeckSummary {
    pub id: i64,
    pub name: String,
    pub cards: u64,
    pub created: u64,
    pub updated: u64,
}

/// Um cartão guardado num baralho.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedCard {
    pub id: i64,
    pub deck_id: i64,
    #[serde(flatten)]
    pub card: Card,
    pub created: u64,
}

pub struct Decks {
    conn: Connection,
}

impl Decks {
    pub fn open(path: &Path) -> Result<Decks> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        Decks::init(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Decks> {
        Decks::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Decks> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.execute_batch(SCHEMA)?;
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(Decks { conn })
    }

    /// Cria um baralho com os cartões (repetidos entram uma vez).
    pub fn create(&self, name: &str, cards: &[Card], now: u64) -> Result<DeckSummary> {
        let name = clean_name(name)?;
        if self.find(&name)?.is_some() {
            return Err(Error::DuplicateName(name));
        }
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO decks (name, created, updated) VALUES (?1, ?2, ?2)",
            params![name, now as i64],
        )?;
        let id = tx.last_insert_rowid();
        insert_cards(&tx, id, cards, now)?;
        tx.commit()?;
        self.get(id)
    }

    /// Baralho pelo nome (sem diferenciar maiúsculas).
    pub fn find(&self, name: &str) -> Result<Option<DeckSummary>> {
        let id: Option<i64> = self
            .conn
            .query_row("SELECT id FROM decks WHERE name = ?1", [name.trim()], |r| {
                r.get(0)
            })
            .optional()?;
        id.map(|id| self.get(id)).transpose()
    }

    pub fn get(&self, id: i64) -> Result<DeckSummary> {
        self.conn
            .query_row(
                "SELECT d.id, d.name, (SELECT COUNT(*) FROM cards c WHERE c.deck_id = d.id),
                        d.created, d.updated
                 FROM decks d WHERE d.id = ?1",
                [id],
                summary,
            )
            .optional()?
            .ok_or(Error::NoDeck(id))
    }

    /// Todos os baralhos, o mexido por último primeiro.
    pub fn list(&self) -> Result<Vec<DeckSummary>> {
        Ok(self
            .conn
            .prepare(
                "SELECT d.id, d.name, (SELECT COUNT(*) FROM cards c WHERE c.deck_id = d.id),
                        d.created, d.updated
                 FROM decks d ORDER BY d.updated DESC, d.id DESC",
            )?
            .query_map([], summary)?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Os cartões de um baralho, na ordem em que entraram.
    pub fn cards(&self, deck_id: i64) -> Result<Vec<SavedCard>> {
        self.get(deck_id)?;
        Ok(self
            .conn
            .prepare(
                "SELECT id, deck_id, front, back, example, pos, lang, source, count, tags, created
                 FROM cards WHERE deck_id = ?1 ORDER BY id",
            )?
            .query_map([deck_id], |r| {
                let source: String = r.get(7)?;
                let tags: String = r.get(9)?;
                Ok(SavedCard {
                    id: r.get(0)?,
                    deck_id: r.get(1)?,
                    card: Card {
                        front: r.get(2)?,
                        back: r.get(3)?,
                        example: r.get(4)?,
                        pos: r.get(5)?,
                        lang: r.get(6)?,
                        source: Source::parse(&source),
                        count: r.get::<_, i64>(8)? as u64,
                        tags: tags.split_whitespace().map(String::from).collect(),
                    },
                    created: r.get::<_, i64>(10)? as u64,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Junta cartões a um baralho. Devolve quantos entraram (os que já
    /// estavam, pela frente, ficam como estão).
    pub fn add_cards(&self, deck_id: i64, cards: &[Card], now: u64) -> Result<usize> {
        self.get(deck_id)?;
        let tx = self.conn.unchecked_transaction()?;
        let n = insert_cards(&tx, deck_id, cards, now)?;
        touch(&tx, deck_id, now)?;
        tx.commit()?;
        Ok(n)
    }

    pub fn rename(&self, deck_id: i64, name: &str, now: u64) -> Result<DeckSummary> {
        let name = clean_name(name)?;
        if let Some(other) = self.find(&name)?
            && other.id != deck_id
        {
            return Err(Error::DuplicateName(name));
        }
        let n = self.conn.execute(
            "UPDATE decks SET name = ?2, updated = ?3 WHERE id = ?1",
            params![deck_id, name, now as i64],
        )?;
        if n == 0 {
            return Err(Error::NoDeck(deck_id));
        }
        self.get(deck_id)
    }

    /// Apaga o baralho e os cartões dele.
    pub fn delete(&self, deck_id: i64) -> Result<bool> {
        Ok(self
            .conn
            .execute("DELETE FROM decks WHERE id = ?1", [deck_id])?
            > 0)
    }

    /// Troca o conteúdo de um cartão. `false` se não existe ou se a nova
    /// frente repete outro cartão do baralho.
    pub fn update_card(&self, card_id: i64, card: &Card, now: u64) -> Result<bool> {
        let Some(deck_id) = self.deck_of(card_id)? else {
            return Ok(false);
        };
        let n = self.conn.execute(
            "UPDATE OR IGNORE cards SET key = ?2, front = ?3, back = ?4, example = ?5, pos = ?6,
                    lang = ?7, tags = ?8
             WHERE id = ?1",
            params![
                card_id,
                card.key(),
                card.front.trim(),
                card.back.trim(),
                card.example
                    .as_deref()
                    .map(str::trim)
                    .filter(|e| !e.is_empty()),
                card.pos,
                card.lang,
                tags_text(&card.tags),
            ],
        )?;
        if n > 0 {
            touch(&self.conn, deck_id, now)?;
        }
        Ok(n > 0)
    }

    pub fn remove_card(&self, card_id: i64, now: u64) -> Result<bool> {
        let Some(deck_id) = self.deck_of(card_id)? else {
            return Ok(false);
        };
        self.conn
            .execute("DELETE FROM cards WHERE id = ?1", [card_id])?;
        touch(&self.conn, deck_id, now)?;
        Ok(true)
    }

    /// O CSV de um baralho; sem `deck` nas opções, usa o nome dele.
    pub fn deck_csv(&self, deck_id: i64, opts: &CsvOptions) -> Result<String> {
        let deck = self.get(deck_id)?;
        let cards: Vec<Card> = self.cards(deck_id)?.into_iter().map(|c| c.card).collect();
        let opts = CsvOptions {
            deck: opts.deck.clone().or(Some(deck.name)),
            ..opts.clone()
        };
        Ok(to_csv(&cards, &opts))
    }

    fn deck_of(&self, card_id: i64) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row("SELECT deck_id FROM cards WHERE id = ?1", [card_id], |r| {
                r.get(0)
            })
            .optional()?)
    }
}

fn tags_text(tags: &[String]) -> String {
    tags.iter()
        .map(|t| t.split_whitespace().collect::<Vec<_>>().join("_"))
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn clean_name(name: &str) -> Result<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        Err(Error::EmptyName)
    } else {
        Ok(name)
    }
}

fn touch(conn: &Connection, deck_id: i64, now: u64) -> Result<()> {
    conn.execute(
        "UPDATE decks SET updated = ?2 WHERE id = ?1",
        params![deck_id, now as i64],
    )?;
    Ok(())
}

fn insert_cards(conn: &Connection, deck_id: i64, cards: &[Card], now: u64) -> Result<usize> {
    let mut stmt = conn.prepare(
        "INSERT OR IGNORE INTO cards
             (deck_id, key, front, back, example, pos, lang, source, count, tags, created)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )?;
    let mut n = 0;
    for c in cards {
        if c.front.trim().is_empty() || c.back.trim().is_empty() {
            continue;
        }
        n += stmt.execute(params![
            deck_id,
            c.key(),
            c.front.trim(),
            c.back.trim(),
            c.example
                .as_deref()
                .map(str::trim)
                .filter(|e| !e.is_empty()),
            c.pos,
            c.lang,
            c.source.as_str(),
            c.count as i64,
            tags_text(&c.tags),
            now as i64,
        ])?;
    }
    Ok(n)
}

fn summary(r: &rusqlite::Row<'_>) -> rusqlite::Result<DeckSummary> {
    Ok(DeckSummary {
        id: r.get(0)?,
        name: r.get(1)?,
        cards: r.get::<_, i64>(2)? as u64,
        created: r.get::<_, i64>(3)? as u64,
        updated: r.get::<_, i64>(4)? as u64,
    })
}
