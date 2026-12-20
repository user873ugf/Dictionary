//! Histórico unificado e estatísticas.
//!
//! Tudo que o usuário faz fica num só arquivo SQLite (`history.sqlite`, na
//! pasta de dados do app), uma linha por evento:
//!
//! - [`Kind::Lookup`]: palavra consultada no dicionário;
//! - [`Kind::Translation`]: tradução, seja de uma palavra (dicionário
//!   bilíngue), de uma frase (tradutor) ou de um texto ou arquivo (aba Traduzir);
//! - [`Kind::Correction`]: erro apontado pelo corretor, com a categoria, a
//!   regra e a correção aceita.
//!
//! A lista do Histórico mostra cada texto uma vez (a ocorrência mais recente,
//! com quantas vezes apareceu); as [`Stats`] contam todas as ocorrências.
//! Diferente do antigo `history.json`, nada é apagado ao consultar de novo:
//! só os eventos mais antigos saem quando passam de [`MAX_EVENTS`].

use std::fs;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

/// Eventos guardados; os mais antigos saem.
pub const MAX_EVENTS: i64 = 100_000;

/// Textos maiores que isso (frases longas) são cortados antes de guardar.
pub const MAX_TEXT_CHARS: usize = 300;

/// Versão do esquema (`PRAGMA user_version`).
pub const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS events (
    id          INTEGER PRIMARY KEY,
    at          INTEGER NOT NULL,           -- ms desde 1970 (UTC)
    kind        TEXT    NOT NULL,           -- lookup | translation | correction
    origin      TEXT    NOT NULL,           -- popup | main | translate_tab | file | checker | global
    text        TEXT    NOT NULL,           -- consulta, texto traduzido ou trecho com erro
    key         TEXT    NOT NULL,           -- text normalizado (minúsculas, espaços colapsados)
    is_word     INTEGER NOT NULL DEFAULT 0, -- palavra ou expressão curta (não frase)
    lang        TEXT,                       -- idioma do texto (pt, en, pt-BR...)
    target_lang TEXT,                       -- tradução: idioma de destino
    result      TEXT,                       -- tradução, ou correção aceita
    lemma       TEXT,                       -- palavra: lema do verbete (went -> go)
    pos         TEXT,                       -- palavra: classe gramatical; '' = não achada
    category    TEXT,                       -- correção: spelling, grammar, punctuation...
    rule        TEXT,                       -- correção: id da regra
    message     TEXT,                       -- correção: descrição da regra
    context     TEXT                        -- correção: frase em que o erro apareceu
);
CREATE INDEX IF NOT EXISTS events_at ON events(at);
CREATE INDEX IF NOT EXISTS events_kind_key ON events(kind, key);
";

#[derive(Debug)]
pub enum Error {
    Sqlite(rusqlite::Error),
    Io(std::io::Error),
}

impl std::error::Error for Error {}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Sqlite(e) => write!(f, "histórico (SQLite): {e}"),
            Error::Io(e) => write!(f, "histórico: {e}"),
        }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Lookup,
    Translation,
    Correction,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Lookup, Kind::Translation, Kind::Correction];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Lookup => "lookup",
            Kind::Translation => "translation",
            Kind::Correction => "correction",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.as_str() == s)
    }
}

/// Onde o evento aconteceu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// Popup aberto pelo atalho.
    Popup,
    /// Busca da janela principal.
    Main,
    /// Aba Traduzir, texto digitado ou colado.
    TranslateTab,
    /// Aba Traduzir, arquivo (.txt, .docx, .pdf).
    File,
    /// Aba Corrigir ou atalho do corretor.
    Checker,
    /// Corretor no PC inteiro (só o erro, sem a frase nem o app).
    Global,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Popup => "popup",
            Origin::Main => "main",
            Origin::TranslateTab => "translate_tab",
            Origin::File => "file",
            Origin::Checker => "checker",
            Origin::Global => "global",
        }
    }

    pub fn parse(s: &str) -> Origin {
        match s {
            "popup" => Origin::Popup,
            "translate_tab" => Origin::TranslateTab,
            "file" => Origin::File,
            "checker" => Origin::Checker,
            "global" => Origin::Global,
            _ => Origin::Main,
        }
    }
}

/// Um evento a gravar. Os campos opcionais que não se aplicam ao tipo ficam `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewEvent {
    pub kind: Kind,
    pub origin: Origin,
    pub text: String,
    #[serde(default)]
    pub is_word: bool,
    #[serde(default)]
    pub lang: Option<String>,
    #[serde(default)]
    pub target_lang: Option<String>,
    #[serde(default)]
    pub result: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub rule: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub context: Option<String>,
}

impl NewEvent {
    pub fn new(kind: Kind, origin: Origin, text: impl Into<String>) -> NewEvent {
        NewEvent {
            kind,
            origin,
            text: text.into(),
            is_word: false,
            lang: None,
            target_lang: None,
            result: None,
            category: None,
            rule: None,
            message: None,
            context: None,
        }
    }
}

/// Um item da lista do Histórico: a ocorrência mais recente de um texto
/// naquele tipo, e quantas vezes ele apareceu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryItem {
    pub id: i64,
    pub kind: Kind,
    pub origin: Origin,
    pub text: String,
    pub is_word: bool,
    /// Milissegundos desde 1970 (UTC).
    pub at: u64,
    pub count: u64,
    pub lang: Option<String>,
    pub target_lang: Option<String>,
    pub result: Option<String>,
    pub lemma: Option<String>,
    pub pos: Option<String>,
    pub category: Option<String>,
}

/// Lema e classe gramatical de uma palavra, achados no dicionário depois de gravar.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WordInfo {
    pub lang: Option<String>,
    pub lemma: Option<String>,
    pub pos: Option<String>,
}

/// O que as Estatísticas querem saber.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct StatsQuery {
    /// Só eventos a partir daqui (ms); `None` = tudo.
    #[serde(default)]
    pub since: Option<u64>,
    /// Diferença do fuso local para o UTC em minutos (UTC-3 = -180), para
    /// agrupar por dia local.
    #[serde(default)]
    pub tz_offset_min: i64,
    /// Tamanho das listas de "mais".
    #[serde(default = "default_limit")]
    pub limit: usize,
    /// Dias por ponto da tendência de erros (1 = por dia, 7 = por semana).
    #[serde(default = "default_bucket")]
    pub bucket_days: u32,
}

fn default_limit() -> usize {
    10
}
fn default_bucket() -> u32 {
    1
}

impl Default for StatsQuery {
    fn default() -> Self {
        StatsQuery {
            since: None,
            tz_offset_min: 0,
            limit: default_limit(),
            bucket_days: default_bucket(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Totals {
    pub lookups: u64,
    pub translations: u64,
    pub corrections: u64,
    /// Palavras diferentes consultadas ou traduzidas.
    pub distinct_words: u64,
    /// Correções em que uma sugestão foi aceita.
    pub accepted_corrections: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WordCount {
    pub text: String,
    pub count: u64,
    pub lemma: Option<String>,
    pub pos: Option<String>,
    pub lang: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TranslationCount {
    pub text: String,
    pub count: u64,
    pub is_word: bool,
    /// A tradução mais recente guardada, se houver.
    pub result: Option<String>,
    pub lang: Option<String>,
    pub target_lang: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LabelCount {
    pub label: String,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorCount {
    pub text: String,
    pub count: u64,
    pub category: Option<String>,
    pub rule: Option<String>,
    pub message: Option<String>,
    /// A correção aceita mais recente, se houver.
    pub correction: Option<String>,
}

/// Erros de uma categoria num período da tendência.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TrendPoint {
    /// Início do período, em ms (meia-noite local, contada em UTC).
    pub start: u64,
    pub category: String,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Stats {
    pub totals: Totals,
    /// Palavras mais consultadas ou traduzidas.
    pub top_words: Vec<WordCount>,
    /// Traduções mais frequentes (palavras e frases).
    pub top_translations: Vec<TranslationCount>,
    /// Classe gramatical das palavras buscadas (cada busca conta).
    pub parts_of_speech: Vec<LabelCount>,
    pub error_categories: Vec<LabelCount>,
    pub top_errors: Vec<ErrorCount>,
    pub error_trend: Vec<TrendPoint>,
    /// Primeiro evento guardado (ms), para dizer "desde quando".
    pub first_at: Option<u64>,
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

fn clean_opt(text: Option<&str>) -> Option<String> {
    text.map(clean).filter(|t| !t.is_empty())
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        Store::init(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Store> {
        Store::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Store> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.execute_batch(SCHEMA)?;
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(Store { conn })
    }

    /// Grava um evento com a hora `at` (ms). Devolve o id, ou `None` se o
    /// texto ficou vazio.
    pub fn record(&self, event: &NewEvent, at: u64) -> Result<Option<i64>> {
        let text = clean(&event.text);
        if text.is_empty() {
            return Ok(None);
        }
        self.conn.execute(
            "INSERT INTO events (at, kind, origin, text, key, is_word, lang, target_lang,
                                 result, category, rule, message, context)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                at as i64,
                event.kind.as_str(),
                event.origin.as_str(),
                text,
                key(&text),
                event.is_word,
                clean_opt(event.lang.as_deref()),
                clean_opt(event.target_lang.as_deref()),
                clean_opt(event.result.as_deref()),
                clean_opt(event.category.as_deref()),
                clean_opt(event.rule.as_deref()),
                clean_opt(event.message.as_deref()),
                clean_opt(event.context.as_deref()),
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        self.conn
            .execute("DELETE FROM events WHERE id <= ?1", [id - MAX_EVENTS])?;
        Ok(Some(id))
    }

    /// Completa um evento de palavra com o que o dicionário achou. `pos`
    /// vazio marca "procurada, sem verbete", para não procurar de novo.
    pub fn set_word_info(&self, id: i64, info: &WordInfo) -> Result<()> {
        self.conn.execute(
            "UPDATE events SET lang = COALESCE(lang, ?2), lemma = ?3, pos = ?4 WHERE id = ?1",
            params![
                id,
                info.lang,
                info.lemma,
                info.pos.clone().unwrap_or_default()
            ],
        )?;
        Ok(())
    }

    /// Troca o `result` de um evento: a sugestão do corretor aceita depois
    /// que o erro foi gravado (`None` desfaz), ou a tradução que chegou depois.
    pub fn set_result(&self, id: i64, result: Option<&str>) -> Result<bool> {
        Ok(self.conn.execute(
            "UPDATE events SET result = ?2 WHERE id = ?1",
            params![id, clean_opt(result)],
        )? > 0)
    }

    /// Palavras ainda sem classe gramatical (eventos importados do
    /// `history.json` ou gravados antes de o dicionário abrir).
    pub fn words_missing_info(&self, limit: usize) -> Result<Vec<(i64, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, text FROM events
             WHERE is_word = 1 AND pos IS NULL AND kind <> 'correction'
             ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A lista do Histórico: cada texto uma vez por tipo, o mais recente primeiro.
    pub fn list(&self, kind: Option<Kind>, filter: &str, limit: usize) -> Result<Vec<HistoryItem>> {
        let pattern = format!("%{}%", escape_like(&key(filter)));
        let mut stmt = self.conn.prepare(
            "SELECT e.id, e.kind, e.origin, e.text, e.is_word, e.at, g.n, e.lang, e.target_lang,
                    e.result, e.lemma, e.pos, e.category
             FROM (SELECT MAX(id) AS id, COUNT(*) AS n FROM events
                   WHERE (?1 IS NULL OR kind = ?1) AND key LIKE ?2 ESCAPE '\\'
                   GROUP BY kind, key) g
             JOIN events e ON e.id = g.id
             ORDER BY e.id DESC LIMIT ?3",
        )?;
        let rows = stmt.query_map(
            params![kind.map(Kind::as_str), pattern, limit as i64],
            history_item,
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Tira um texto do histórico (todas as ocorrências daquele tipo, ou de
    /// todos os tipos com `kind = None`). Devolve quantos eventos saíram.
    pub fn remove(&self, kind: Option<Kind>, text: &str) -> Result<usize> {
        Ok(self.conn.execute(
            "DELETE FROM events WHERE key = ?1 AND (?2 IS NULL OR kind = ?2)",
            params![key(text), kind.map(Kind::as_str)],
        )?)
    }

    /// Apaga o histórico de um tipo, ou tudo com `None`.
    pub fn clear(&self, kind: Option<Kind>) -> Result<usize> {
        Ok(self.conn.execute(
            "DELETE FROM events WHERE ?1 IS NULL OR kind = ?1",
            params![kind.map(Kind::as_str)],
        )?)
    }

    pub fn count(&self) -> Result<u64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM events", [], |r| r.get::<_, i64>(0))?
            as u64)
    }

    /// Importa o `history.json` da fase 6 (só se o banco estiver vazio).
    /// Devolve quantos itens entraram.
    pub fn import_legacy_json(&self, json: &str) -> Result<usize> {
        #[derive(Deserialize)]
        struct Legacy {
            text: String,
            kind: String,
            origin: String,
            at: u64,
        }
        if self.count()? > 0 {
            return Ok(0);
        }
        let Ok(mut items) = serde_json::from_str::<Vec<Legacy>>(json) else {
            return Ok(0);
        };
        // O arquivo vinha do mais novo para o mais velho; os ids crescem com o tempo.
        items.sort_by_key(|i| i.at);
        let tx = self.conn.unchecked_transaction()?;
        let mut n = 0;
        for item in items {
            let is_word = item.kind == "word";
            let kind = if is_word {
                Kind::Lookup
            } else {
                Kind::Translation
            };
            let mut event = NewEvent::new(kind, Origin::parse(&item.origin), item.text);
            event.is_word = is_word;
            if self.record(&event, item.at)?.is_some() {
                n += 1;
            }
        }
        tx.commit()?;
        Ok(n)
    }

    pub fn stats(&self, q: &StatsQuery) -> Result<Stats> {
        let since = q.since.unwrap_or(0) as i64;
        let limit = q.limit.max(1) as i64;
        let c = &self.conn;

        let count = |sql: &str| -> Result<u64> {
            Ok(c.query_row(sql, [since], |r| r.get::<_, i64>(0))? as u64)
        };
        let totals = Totals {
            lookups: count("SELECT COUNT(*) FROM events WHERE at >= ?1 AND kind = 'lookup'")?,
            translations: count(
                "SELECT COUNT(*) FROM events WHERE at >= ?1 AND kind = 'translation'",
            )?,
            corrections: count(
                "SELECT COUNT(*) FROM events WHERE at >= ?1 AND kind = 'correction'",
            )?,
            distinct_words: count(
                "SELECT COUNT(DISTINCT key) FROM events
                 WHERE at >= ?1 AND is_word = 1 AND kind <> 'correction'",
            )?,
            accepted_corrections: count(
                "SELECT COUNT(*) FROM events
                 WHERE at >= ?1 AND kind = 'correction' AND result IS NOT NULL",
            )?,
        };

        let top_words = c
            .prepare(
                "SELECT e.text, g.n, e.lemma, NULLIF(e.pos, ''), e.lang
                 FROM (SELECT MAX(id) AS id, COUNT(*) AS n FROM events
                       WHERE at >= ?1 AND is_word = 1 AND kind <> 'correction'
                       GROUP BY key) g
                 JOIN events e ON e.id = g.id
                 ORDER BY g.n DESC, g.id DESC LIMIT ?2",
            )?
            .query_map(params![since, limit], |r| {
                Ok(WordCount {
                    text: r.get(0)?,
                    count: r.get::<_, i64>(1)? as u64,
                    lemma: r.get(2)?,
                    pos: r.get(3)?,
                    lang: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let top_translations = c
            .prepare(
                "SELECT e.text, g.n, e.is_word,
                        (SELECT result FROM events r
                         WHERE r.kind = 'translation' AND r.key = e.key AND r.result IS NOT NULL
                         ORDER BY r.id DESC LIMIT 1),
                        e.lang, e.target_lang
                 FROM (SELECT MAX(id) AS id, COUNT(*) AS n FROM events
                       WHERE at >= ?1 AND kind = 'translation'
                       GROUP BY key) g
                 JOIN events e ON e.id = g.id
                 ORDER BY g.n DESC, g.id DESC LIMIT ?2",
            )?
            .query_map(params![since, limit], |r| {
                Ok(TranslationCount {
                    text: r.get(0)?,
                    count: r.get::<_, i64>(1)? as u64,
                    is_word: r.get(2)?,
                    result: r.get(3)?,
                    lang: r.get(4)?,
                    target_lang: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let labels = |sql: &str| -> Result<Vec<LabelCount>> {
            Ok(c.prepare(sql)?
                .query_map([since], |r| {
                    Ok(LabelCount {
                        label: r.get(0)?,
                        count: r.get::<_, i64>(1)? as u64,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?)
        };
        let parts_of_speech = labels(
            "SELECT pos, COUNT(*) AS n FROM events
             WHERE at >= ?1 AND is_word = 1 AND kind <> 'correction' AND pos <> ''
             GROUP BY pos ORDER BY n DESC, pos",
        )?;
        let error_categories = labels(
            "SELECT COALESCE(category, 'other') AS cat, COUNT(*) AS n FROM events
             WHERE at >= ?1 AND kind = 'correction'
             GROUP BY cat ORDER BY n DESC, cat",
        )?;

        let top_errors = c
            .prepare(
                "SELECT e.text, g.n, e.category, e.rule, e.message,
                        (SELECT result FROM events r
                         WHERE r.kind = 'correction' AND r.key = e.key
                           AND COALESCE(r.rule, '') = COALESCE(e.rule, '')
                           AND r.result IS NOT NULL
                         ORDER BY r.id DESC LIMIT 1)
                 FROM (SELECT MAX(id) AS id, COUNT(*) AS n FROM events
                       WHERE at >= ?1 AND kind = 'correction'
                       GROUP BY key, COALESCE(rule, '')) g
                 JOIN events e ON e.id = g.id
                 ORDER BY g.n DESC, g.id DESC LIMIT ?2",
            )?
            .query_map(params![since, limit], |r| {
                Ok(ErrorCount {
                    text: r.get(0)?,
                    count: r.get::<_, i64>(1)? as u64,
                    category: r.get(2)?,
                    rule: r.get(3)?,
                    message: r.get(4)?,
                    correction: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        // Agrupa por dia local: desloca para o fuso, corta no período e volta.
        let offset = q.tz_offset_min * 60_000;
        let bucket = i64::from(q.bucket_days.max(1)) * 86_400_000;
        let error_trend = c
            .prepare(
                "SELECT ((at + ?2) / ?3) * ?3 - ?2 AS start,
                        COALESCE(category, 'other') AS cat, COUNT(*)
                 FROM events WHERE at >= ?1 AND kind = 'correction'
                 GROUP BY start, cat ORDER BY start, cat",
            )?
            .query_map(params![since, offset, bucket], |r| {
                Ok(TrendPoint {
                    start: r.get::<_, i64>(0)?.max(0) as u64,
                    category: r.get(1)?,
                    count: r.get::<_, i64>(2)? as u64,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let first_at = c
            .query_row("SELECT MIN(at) FROM events", [], |r| {
                r.get::<_, Option<i64>>(0)
            })
            .optional()?
            .flatten()
            .map(|v| v as u64);

        Ok(Stats {
            totals,
            top_words,
            top_translations,
            parts_of_speech,
            error_categories,
            top_errors,
            error_trend,
            first_at,
        })
    }
}

impl Store {
    /// Os erros do corretor agrupados por trecho e regra, os mais
    /// frequentes primeiro, com a frase mais recente em que apareceram
    /// (para o servidor MCP).
    pub fn errors(&self, q: &ErrorQuery) -> Result<Vec<ErrorDetail>> {
        let lang = q
            .lang
            .as_deref()
            .map(|l| format!("{}%", escape_like(&l.to_lowercase())));
        let mut stmt = self.conn.prepare(
            "SELECT e.text, g.n, e.category, e.rule, e.message,
                    (SELECT result FROM events r
                     WHERE r.kind = 'correction' AND r.key = e.key
                       AND COALESCE(r.rule, '') = COALESCE(e.rule, '')
                       AND r.result IS NOT NULL
                     ORDER BY r.id DESC LIMIT 1),
                    e.lang, e.context, e.at
             FROM (SELECT MAX(id) AS id, COUNT(*) AS n FROM events
                   WHERE kind = 'correction' AND at >= ?1
                     AND (?2 IS NULL OR COALESCE(category, 'other') = ?2)
                     AND (?3 IS NULL OR LOWER(COALESCE(lang, '')) LIKE ?3 ESCAPE '\\')
                   GROUP BY key, COALESCE(rule, '')) g
             JOIN events e ON e.id = g.id
             ORDER BY g.n DESC, g.id DESC LIMIT ?4",
        )?;
        let rows = stmt.query_map(
            params![
                q.since.unwrap_or(0) as i64,
                q.category,
                lang,
                q.limit.max(1) as i64
            ],
            |r| {
                Ok(ErrorDetail {
                    text: r.get(0)?,
                    count: r.get::<_, i64>(1)? as u64,
                    category: r.get(2)?,
                    rule: r.get(3)?,
                    message: r.get(4)?,
                    correction: r.get(5)?,
                    lang: r.get(6)?,
                    context: r.get(7)?,
                    last_at: r.get::<_, i64>(8)? as u64,
                })
            },
        )?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}

/// Filtros de [`Store::errors`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ErrorQuery {
    /// Só a partir daqui (ms).
    pub since: Option<u64>,
    /// spelling, grammar, punctuation...
    pub category: Option<String>,
    /// Prefixo do idioma ("pt", "en-US").
    pub lang: Option<String>,
    pub limit: usize,
}

/// Um erro do corretor, com quantas vezes apareceu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorDetail {
    pub text: String,
    pub count: u64,
    pub category: Option<String>,
    pub rule: Option<String>,
    pub message: Option<String>,
    /// A correção aceita mais recente, se houver.
    pub correction: Option<String>,
    pub lang: Option<String>,
    /// A frase da ocorrência mais recente.
    pub context: Option<String>,
    /// Ocorrência mais recente (ms).
    pub last_at: u64,
}

/// O que a exportação para flashcards quer do histórico.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportFilter {
    pub kind: Kind,
    /// Só eventos a partir daqui (ms).
    pub since: Option<u64>,
    /// Só eventos antes daqui (ms).
    pub until: Option<u64>,
    /// Ocorrências mínimas no período.
    pub min_count: u64,
    pub limit: usize,
}

/// Um texto do histórico agrupado para a exportação: a ocorrência mais
/// recente no período, quantas vezes apareceu e o resultado mais recente.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportItem {
    pub kind: Kind,
    pub text: String,
    pub count: u64,
    pub is_word: bool,
    /// Milissegundos desde 1970 (UTC) da ocorrência mais recente.
    pub at: u64,
    pub lang: Option<String>,
    pub target_lang: Option<String>,
    /// Tradução ou correção aceita mais recente (de qualquer época).
    pub result: Option<String>,
    pub lemma: Option<String>,
    pub pos: Option<String>,
    pub category: Option<String>,
    pub rule: Option<String>,
    pub message: Option<String>,
    pub context: Option<String>,
}

impl Store {
    /// Textos de um tipo para virar flashcards: os mais frequentes primeiro.
    /// Correções agrupam por texto e regra, como em [`Stats::top_errors`].
    pub fn export_items(&self, f: &ExportFilter) -> Result<Vec<ExportItem>> {
        let group = if f.kind == Kind::Correction {
            "key, COALESCE(rule, '')"
        } else {
            "key"
        };
        let sql = format!(
            "SELECT e.kind, e.text, g.n, e.is_word, e.at, e.lang, e.target_lang,
                    (SELECT result FROM events r
                     WHERE r.kind = e.kind AND r.key = e.key
                       AND COALESCE(r.rule, '') = COALESCE(e.rule, '')
                       AND r.result IS NOT NULL
                     ORDER BY r.id DESC LIMIT 1),
                    e.lemma, NULLIF(e.pos, ''), e.category, e.rule, e.message, e.context
             FROM (SELECT MAX(id) AS id, COUNT(*) AS n FROM events
                   WHERE kind = ?1 AND at >= ?2 AND at < ?3
                   GROUP BY {group}) g
             JOIN events e ON e.id = g.id
             WHERE g.n >= ?4
             ORDER BY g.n DESC, g.id DESC LIMIT ?5"
        );
        let rows = self
            .conn
            .prepare(&sql)?
            .query_map(
                params![
                    f.kind.as_str(),
                    f.since.unwrap_or(0) as i64,
                    f.until.map_or(i64::MAX, |u| u as i64),
                    f.min_count.max(1) as i64,
                    f.limit as i64,
                ],
                |r| {
                    let kind: String = r.get(0)?;
                    Ok(ExportItem {
                        kind: Kind::parse(&kind).unwrap_or(Kind::Lookup),
                        text: r.get(1)?,
                        count: r.get::<_, i64>(2)? as u64,
                        is_word: r.get(3)?,
                        at: r.get::<_, i64>(4)? as u64,
                        lang: r.get(5)?,
                        target_lang: r.get(6)?,
                        result: r.get(7)?,
                        lemma: r.get(8)?,
                        pos: r.get(9)?,
                        category: r.get(10)?,
                        rule: r.get(11)?,
                        message: r.get(12)?,
                        context: r.get(13)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// A tradução mais recente guardada para um texto (para os favoritos).
    pub fn latest_translation(&self, text: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT result FROM events
                 WHERE kind = 'translation' AND key = ?1 AND result IS NOT NULL
                 ORDER BY id DESC LIMIT 1",
                [key(text)],
                |r| r.get(0),
            )
            .optional()?)
    }
}

fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn history_item(r: &Row<'_>) -> rusqlite::Result<HistoryItem> {
    let kind: String = r.get(1)?;
    let origin: String = r.get(2)?;
    let pos: Option<String> = r.get(11)?;
    Ok(HistoryItem {
        id: r.get(0)?,
        kind: Kind::parse(&kind).unwrap_or(Kind::Lookup),
        origin: Origin::parse(&origin),
        text: r.get(3)?,
        is_word: r.get(4)?,
        at: r.get::<_, i64>(5)? as u64,
        count: r.get::<_, i64>(6)? as u64,
        lang: r.get(7)?,
        target_lang: r.get(8)?,
        result: r.get(9)?,
        lemma: r.get(10)?,
        pos: pos.filter(|p| !p.is_empty()),
        category: r.get(12)?,
    })
}

#[cfg(test)]
mod tests;
