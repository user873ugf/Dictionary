//! Busca num pacote bilíngue (`en-pt.sqlite`): a palavra inglesa com as
//! traduções portuguesas agrupadas por classe gramatical, as mais
//! frequentes primeiro, e frases de exemplo bilíngues.

use crate::model::{BilingualEntry, BilingualResult, Example, Inflection, Match, WordTranslation};
use crate::schema::BILINGUAL_SCHEMA_VERSION;
use crate::{DictionaryPack, Error, Language, Result, lookup_key, normalize};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

/// Exemplos carregados por tradução.
const EXAMPLES_PER_TRANSLATION: usize = 2;
/// Só as primeiras traduções de cada classe recebem exemplos (as outras
/// raramente aparecem na tela e cada uma custa uma consulta).
const TRANSLATIONS_WITH_EXAMPLES: usize = 6;

/// Um pacote bilíngue aberto para leitura.
pub struct Bilingual {
    pack: DictionaryPack,
    path: PathBuf,
    entries: usize,
    conn: Mutex<Connection>,
}

impl Bilingual {
    pub fn open(path: &Path) -> Result<Bilingual> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.execute_batch(
            "PRAGMA query_only = ON; PRAGMA cache_size = -16000; PRAGMA mmap_size = 268435456;",
        )?;
        let meta = |key: &str| -> Result<Option<String>> {
            Ok(conn
                .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
                .optional()?)
        };
        if meta("kind")?.as_deref() != Some("bilingual") {
            return Err(Error::Incompatible(format!(
                "{} não é um pacote bilíngue",
                path.display()
            )));
        }
        let version = meta("schema_version")?.unwrap_or_default();
        if version != BILINGUAL_SCHEMA_VERSION.to_string() {
            return Err(Error::Incompatible(format!(
                "{} tem esquema \"{version}\", o app lê o {BILINGUAL_SCHEMA_VERSION}; gere o pacote de novo com o builder",
                path.display()
            )));
        }
        let lang = |key: &str| -> Result<Language> {
            meta(key)?
                .as_deref()
                .and_then(Language::from_code)
                .ok_or_else(|| Error::Incompatible(format!("{} não diz {key}", path.display())))
        };
        let pack = DictionaryPack::bilingual(lang("source_language")?, lang("target_language")?);
        let entries: i64 = conn.query_row("SELECT count(*) FROM entries", [], |r| r.get(0))?;
        let b = Bilingual {
            pack,
            path: path.to_path_buf(),
            entries: entries as usize,
            conn: Mutex::new(conn),
        };
        // Consulta de aquecimento: a primeira busca de verdade não paga a
        // leitura fria do disco.
        let _ = b.lookup(match pack.source {
            Language::En => "anything",
            Language::Pt => "fazer",
        });
        Ok(b)
    }

    /// Procura cada pacote bilíngue de [`DictionaryPack::DEFAULT`] nas pastas,
    /// na ordem dada; vale o primeiro encontrado. Devolve os abertos e os
    /// erros (caminho, mensagem).
    pub fn open_dirs(dirs: &[PathBuf]) -> (Vec<Bilingual>, Vec<(PathBuf, String)>) {
        let mut found = Vec::new();
        let mut errors = Vec::new();
        for pack in DictionaryPack::DEFAULT
            .iter()
            .filter(|p| !p.is_monolingual())
        {
            let Some(path) = dirs
                .iter()
                .map(|d| d.join(pack.file_name()))
                .find(|p| p.is_file())
            else {
                continue;
            };
            match Bilingual::open(&path) {
                Ok(b) => found.push(b),
                Err(e) => errors.push((path, e.to_string())),
            }
        }
        (found, errors)
    }

    pub fn pack(&self) -> DictionaryPack {
        self.pack
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Número de verbetes (palavra + classe) com tradução.
    pub fn len(&self) -> usize {
        self.entries
    }

    pub fn is_empty(&self) -> bool {
        self.entries == 0
    }

    /// Consulta uma palavra ou expressão do idioma de origem: verbete exato
    /// e, pela tabela de flexões, o lema ("went" → "go").
    pub fn lookup(&self, text: &str) -> Result<BilingualResult> {
        let start = Instant::now();
        let query = normalize(text);
        let key = lookup_key(&query);
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let (entries, inflections) = if key.is_empty() {
            (Vec::new(), Vec::new())
        } else {
            find(&conn, &key)?
        };
        Ok(BilingualResult {
            source: self.pack.source,
            target: self.pack.target,
            query,
            entries,
            inflections,
            elapsed_us: start.elapsed().as_micros() as u64,
        })
    }
}

fn tags(json: Option<String>) -> Vec<String> {
    json.and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default()
}

fn entry_row(r: &rusqlite::Row, matched: Match) -> rusqlite::Result<BilingualEntry> {
    Ok(BilingualEntry {
        id: r.get(0)?,
        word: r.get(1)?,
        pos: r.get(2)?,
        pos_title: r.get(3)?,
        freq: r.get::<_, i64>(4)?.max(0) as u32,
        matched,
        translations: Vec::new(),
    })
}

fn find(conn: &Connection, key: &str) -> Result<(Vec<BilingualEntry>, Vec<Inflection>)> {
    let mut st = conn.prepare_cached(
        "SELECT id, word, pos, pos_title, freq FROM entries WHERE word_key = ?1 ORDER BY id",
    )?;
    let mut exact: Vec<BilingualEntry> = st
        .query_map([key], |r| entry_row(r, Match::Exact))?
        .collect::<rusqlite::Result<_>>()?;

    let mut st = conn.prepare_cached(
        "SELECT form, lemma, pos, tags FROM forms WHERE form_key = ?1 ORDER BY lemma, pos",
    )?;
    let inflections: Vec<Inflection> = st
        .query_map([key], |r| {
            Ok(Inflection {
                form: r.get(0)?,
                lemma: r.get(1)?,
                pos: r.get(2)?,
                tags: tags(r.get(3)?),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;

    let mut seen: HashSet<i64> = exact.iter().map(|e| e.id).collect();
    let mut via_forms = Vec::new();
    let mut st = conn.prepare_cached(
        "SELECT id, word, pos, pos_title, freq FROM entries WHERE word = ?1 ORDER BY id",
    )?;
    for inf in &inflections {
        let candidates: Vec<BilingualEntry> = st
            .query_map([&inf.lemma], |r| entry_row(r, Match::Inflection))?
            .collect::<rusqlite::Result<_>>()?;
        // Só a classe da flexão ("went" → "go" verbo), a não ser que o lema
        // não tenha essa classe.
        let same_pos = candidates.iter().any(|e| e.pos == inf.pos);
        for e in candidates {
            if (!same_pos || e.pos == inf.pos) && seen.insert(e.id) {
                via_forms.push(e);
            }
        }
    }

    // Dentro de cada grupo, a classe mais frequente nos corpora primeiro
    // ("anything" pronome antes de advérbio). `sort_by_key` é estável.
    exact.sort_by_key(|e| std::cmp::Reverse(e.freq));
    via_forms.sort_by_key(|e| std::cmp::Reverse(e.freq));
    // Uma palavra que também é flexão de outra mais comum ("left" é
    // adjetivo e passado de "leave"): o lema vem primeiro quando o verbete
    // exato quase não aparece nos corpora.
    let exact_freq: u32 = exact.iter().map(|e| e.freq).max().unwrap_or(0);
    let forms_freq: u32 = via_forms.iter().map(|e| e.freq).max().unwrap_or(0);
    let mut all: Vec<BilingualEntry> = if forms_freq > exact_freq.saturating_mul(4) {
        via_forms.into_iter().chain(exact).collect()
    } else {
        exact.into_iter().chain(via_forms).collect()
    };

    let mut st = conn.prepare_cached(
        "SELECT word, sense, tags, freq FROM translations WHERE entry_id = ?1 ORDER BY position",
    )?;
    let mut ex = conn.prepare_cached(
        "SELECT text, translated, source FROM examples
         WHERE word_key = ?1 AND translation = ?2 ORDER BY id LIMIT ?3",
    )?;
    for e in &mut all {
        e.translations = st
            .query_map([e.id], |r| {
                Ok(WordTranslation {
                    word: r.get(0)?,
                    sense: r.get(1)?,
                    tags: tags(r.get(2)?),
                    freq: r.get::<_, i64>(3)?.max(0) as u32,
                    examples: Vec::new(),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let word_key = lookup_key(&e.word);
        for t in e.translations.iter_mut().take(TRANSLATIONS_WITH_EXAMPLES) {
            if t.freq == 0 {
                continue;
            }
            t.examples = ex
                .query_map(
                    rusqlite::params![word_key, t.word, EXAMPLES_PER_TRANSLATION as i64],
                    |r| {
                        Ok(Example {
                            text: r.get(0)?,
                            translation: r.get(1)?,
                            source: r.get(2)?,
                        })
                    },
                )?
                .collect::<rusqlite::Result<_>>()?;
        }
    }
    Ok((all, inflections))
}
