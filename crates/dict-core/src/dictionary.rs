//! Busca num pacote SQLite (`en.sqlite`, `pt.sqlite`) e em vários de uma vez.

use crate::index::WordIndex;
use crate::model::*;
use crate::schema::SCHEMA_VERSION;
use crate::{DictionaryPack, Error, Language, Result, lookup_key, normalize};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

/// Quantas sugestões de "você quis dizer" devolver.
const MAX_SUGGESTIONS: usize = 8;

/// Verbetes exatos com pelo menos tantas acepções vêm antes dos lemas
/// achados por flexão: "left" (adjetivo, muitas acepções) antes de "leave",
/// mas "go" antes de "went" (substantivo arcaico, uma acepção).
const MAIN_ENTRY_MIN_SENSES: usize = 3;

/// Um pacote aberto para leitura, com o índice de palavras em memória.
pub struct Dictionary {
    language: Language,
    path: PathBuf,
    conn: Mutex<Connection>,
    index: WordIndex,
    extras: Extras,
}

/// Tabelas opcionais presentes no pacote (veja [`crate::schema::EXTRAS_SQL`]).
#[derive(Debug, Clone, Copy, Default)]
struct Extras {
    verb_forms: bool,
    thesaurus: bool,
}

impl Extras {
    fn detect(conn: &Connection) -> Result<Extras> {
        let has = |name: &str| -> Result<bool> {
            Ok(conn
                .query_row(
                    "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
                    [name],
                    |_| Ok(()),
                )
                .optional()?
                .is_some())
        };
        Ok(Extras {
            verb_forms: has("verb_forms")?,
            thesaurus: has("thesaurus")?,
        })
    }
}

impl Dictionary {
    /// Abre um pacote. Na primeira vez gera o índice de palavras (alguns
    /// segundos para `en.sqlite`) e o grava ao lado do pacote.
    pub fn open(path: &Path) -> Result<Dictionary> {
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        // mmap evita uma cópia por página lida (ajuda bastante no Windows).
        conn.execute_batch(
            "PRAGMA query_only = ON; PRAGMA cache_size = -32000; PRAGMA mmap_size = 1073741824;",
        )?;
        let meta = |key: &str| -> Result<Option<String>> {
            Ok(conn
                .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
                .optional()?)
        };
        let version = meta("schema_version")?.unwrap_or_default();
        if version != SCHEMA_VERSION.to_string() {
            return Err(Error::Incompatible(format!(
                "{} tem esquema \"{version}\", o app lê o {SCHEMA_VERSION}; gere o pacote de novo com o builder",
                path.display()
            )));
        }
        let language = meta("language")?
            .as_deref()
            .and_then(Language::from_code)
            .ok_or_else(|| Error::Incompatible(format!("{} não diz o idioma", path.display())))?;
        let index = WordIndex::load_or_build(path, &conn)?;
        let extras = Extras::detect(&conn)?;
        let dict = Dictionary {
            language,
            path: path.to_path_buf(),
            conn: Mutex::new(conn),
            index,
            extras,
        };
        dict.warm_up();
        Ok(dict)
    }

    /// Uma consulta de aquecimento: lê do disco as páginas de cima dos
    /// índices e prepara as consultas, para a primeira busca de verdade não
    /// pagar isso (no Windows, com o disco frio, eram dezenas de ms).
    fn warm_up(&self) {
        let word = match self.language {
            Language::En => "went",
            Language::Pt => "fizeram",
        };
        let _ = self.lookup(word);
        let _ = self.search_text(word, 1);
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn index(&self) -> &WordIndex {
        &self.index
    }

    /// Consulta uma palavra ou expressão: verbete exato, lema pela flexão
    /// e, se nada for achado, a mesma palavra com acentos ou sugestões.
    pub fn lookup(&self, text: &str) -> Result<LookupResult> {
        let start = Instant::now();
        let query = normalize(text);
        let key = lookup_key(&query);
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());

        let (mut entries, mut inflections) = find(&conn, &key, self.extras)?;
        let mut corrected = None;
        let mut suggestions = Vec::new();
        if entries.is_empty() && !key.is_empty() {
            suggestions = self.index.similar(&key, MAX_SUGGESTIONS);
            if let Some(first) = suggestions.first().filter(|s| s.same_without_accents) {
                let word = first.word.clone();
                (entries, inflections) = find(&conn, &word, self.extras)?;
                if !entries.is_empty() {
                    corrected = Some(word);
                    suggestions.clear();
                }
            }
        }
        Ok(LookupResult {
            language: self.language,
            query,
            corrected,
            entries,
            inflections,
            suggestions,
            elapsed_us: start.elapsed().as_micros() as u64,
        })
    }

    /// O pacote tem a conjugação completa (tabela `verb_forms`)?
    pub fn has_conjugation(&self) -> bool {
        self.extras.verb_forms
    }

    /// O pacote tem os sinônimos do WordNet (tabela `thesaurus`)?
    pub fn has_thesaurus(&self) -> bool {
        self.extras.thesaurus
    }

    /// As formas do verbo `lemma` ("fazer", "go"), na ordem da tabela do
    /// Wiktionary. Sem a tabela `verb_forms` (pacote antigo), usa a tabela
    /// `forms` e marca o resultado como incompleto. `None` se o verbo não
    /// tiver formas.
    pub fn conjugation(&self, lemma: &str) -> Result<Option<Conjugation>> {
        let lemma = normalize(lemma);
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let sql = if self.extras.verb_forms {
            "SELECT form, tags FROM verb_forms WHERE lemma = ?1 ORDER BY position"
        } else {
            "SELECT form, tags FROM forms WHERE lemma = ?1 AND pos = 'verb'"
        };
        let mut st = conn.prepare_cached(sql)?;
        let forms: Vec<VerbForm> = st
            .query_map([&lemma], |r| {
                Ok(VerbForm {
                    form: r.get(0)?,
                    tags: tags(r.get(1)?),
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        if forms.is_empty() {
            return Ok(None);
        }
        Ok(Some(Conjugation {
            language: self.language,
            lemma,
            forms,
            complete: self.extras.verb_forms,
        }))
    }

    /// Palavras que começam com `prefix`, as mais relevantes primeiro.
    pub fn complete(&self, prefix: &str, limit: usize) -> Vec<String> {
        self.index.complete(&lookup_key(prefix), limit)
    }

    /// Busca de texto completo nas definições e exemplos (FTS5).
    /// Todas as palavras precisam aparecer; acentos são ignorados.
    ///
    /// Ordenar por relevância (bm25) custa caro quando a busca casa com
    /// muitas acepções ("the" em inglês casa com milhões), então: até
    /// 5.000 resultados, ordena por relevância; acima
    /// disso tenta as palavras juntas, como frase; e se ainda for demais,
    /// devolve os primeiros sem ordenar.
    pub fn search_text(&self, text: &str, limit: usize) -> Result<Vec<TextHit>> {
        let terms = fts_terms(text);
        if terms.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let all = terms.join(" ");
        let phrase = format!(
            "\"{}\"",
            terms
                .iter()
                .map(|t| t.trim_matches('"'))
                .collect::<Vec<_>>()
                .join(" ")
        );
        let mut candidates = vec![all.clone()];
        if terms.len() > 1 {
            candidates.push(phrase);
        }
        let mut chosen = None;
        for expr in &candidates {
            if count_matches(&conn, expr, MAX_RANKED_MATCHES)? < MAX_RANKED_MATCHES {
                chosen = Some((expr.as_str(), true));
                break;
            }
        }
        let (expr, ranked) = chosen.unwrap_or((candidates.last().unwrap().as_str(), false));
        let inner = if ranked {
            "SELECT rowid AS id FROM senses_fts WHERE senses_fts MATCH ?1 ORDER BY rank LIMIT ?2"
        } else {
            "SELECT rowid AS id FROM senses_fts WHERE senses_fts MATCH ?1 LIMIT ?2"
        };
        let sql = format!(
            "SELECT e.id, e.word, e.pos, s.gloss
             FROM ({inner}) m
             JOIN senses s ON s.id = m.id
             JOIN entries e ON e.id = s.entry_id"
        );
        let mut st = conn.prepare_cached(&sql)?;
        let hits = st
            .query_map(params![expr, limit as i64], |r| {
                Ok(TextHit {
                    entry_id: r.get(0)?,
                    word: r.get(1)?,
                    pos: r.get(2)?,
                    gloss: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(hits)
    }
}

/// Acima disso a busca de texto não ordena por relevância (ver
/// [`Dictionary::search_text`]).
const MAX_RANKED_MATCHES: usize = 5_000;

/// Conta as acepções que casam com `expr`, parando em `cap`.
fn count_matches(conn: &Connection, expr: &str, cap: usize) -> Result<usize> {
    let mut st = conn.prepare_cached(
        "SELECT count(*) FROM (SELECT 1 FROM senses_fts WHERE senses_fts MATCH ?1 LIMIT ?2)",
    )?;
    let n: i64 = st.query_row(params![expr, cap as i64], |r| r.get(0))?;
    Ok(n as usize)
}

/// Cada palavra entre aspas (o usuário não precisa saber a sintaxe do
/// FTS5, e aspas ou operadores digitados não quebram nada).
fn fts_terms(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{t}\""))
        .collect()
}

fn tags(json: Option<String>) -> Vec<String> {
    json.and_then(|j| serde_json::from_str(&j).ok())
        .unwrap_or_default()
}

/// Verbetes da chave e lemas das flexões, já na ordem de exibição.
fn find(conn: &Connection, key: &str, extras: Extras) -> Result<(Vec<Entry>, Vec<Inflection>)> {
    if key.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut st = conn.prepare_cached(
        "SELECT id, word, pos, pos_title, etymology, tags, is_form_of
         FROM entries WHERE word_key = ?1 ORDER BY id",
    )?;
    let exact: Vec<Entry> = st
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
        "SELECT id, word, pos, pos_title, etymology, tags, is_form_of
         FROM entries WHERE word = ?1 AND is_form_of = 0 ORDER BY id",
    )?;
    for inf in &inflections {
        let candidates: Vec<Entry> = st
            .query_map([&inf.lemma], |r| entry_row(r, Match::Inflection))?
            .collect::<rusqlite::Result<_>>()?;
        // Só a classe da flexão ("went" → "go" verbo, não "go" substantivo),
        // a não ser que o lema não tenha essa classe.
        let same_pos = candidates.iter().any(|e| e.pos == inf.pos);
        for e in candidates {
            if (!same_pos || e.pos == inf.pos) && seen.insert(e.id) {
                via_forms.push(e);
            }
        }
    }

    let mut all: Vec<Entry> = exact.into_iter().chain(via_forms).collect();
    for e in &mut all {
        fill_entry(conn, e, extras)?;
    }
    // Ordem: remissões (curtas), verbetes exatos importantes, lemas das
    // flexões, demais verbetes exatos. `sort_by_key` é estável.
    // Entre os lemas, o de mais acepções primeiro: "went" leva a "go" (69
    // acepções) antes de "gan", "ween" e "wend" (arcaicos).
    all.sort_by_key(|e| match (e.matched, e.is_form_of) {
        (Match::Exact, true) => (0, 0),
        (Match::Exact, false) if e.senses.len() >= MAIN_ENTRY_MIN_SENSES => (1, 0),
        (Match::Inflection, _) => (2, usize::MAX - e.senses.len()),
        (Match::Exact, false) => (3, 0),
    });
    Ok((all, inflections))
}

fn entry_row(r: &rusqlite::Row, matched: Match) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: r.get(0)?,
        word: r.get(1)?,
        pos: r.get(2)?,
        pos_title: r.get(3)?,
        etymology: r.get(4)?,
        tags: tags(r.get(5)?),
        is_form_of: r.get(6)?,
        matched,
        senses: Vec::new(),
        pronunciations: Vec::new(),
        synonyms: Vec::new(),
        antonyms: Vec::new(),
        translations: Vec::new(),
        thesaurus: Vec::new(),
    })
}

/// Carrega acepções, exemplos, relações, traduções e pronúncias.
fn fill_entry(conn: &Connection, e: &mut Entry, extras: Extras) -> Result<()> {
    let mut st = conn.prepare_cached(
        "SELECT id, gloss, tags, form_of FROM senses WHERE entry_id = ?1 ORDER BY position",
    )?;
    e.senses = st
        .query_map([e.id], |r| {
            Ok(Sense {
                id: r.get(0)?,
                gloss: r.get(1)?,
                tags: tags(r.get(2)?),
                form_of: tags(r.get(3)?),
                examples: Vec::new(),
                synonyms: Vec::new(),
                antonyms: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;

    // Uma consulta só para os exemplos de todas as acepções.
    let mut st = conn.prepare_cached(
        "SELECT x.sense_id, x.text, x.translation, x.source
         FROM senses s JOIN examples x ON x.sense_id = s.id
         WHERE s.entry_id = ?1 ORDER BY x.id",
    )?;
    let rows = st
        .query_map([e.id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                Example {
                    text: r.get(1)?,
                    translation: r.get(2)?,
                    source: r.get(3)?,
                },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (sense_id, x) in rows {
        if let Some(s) = e.senses.iter_mut().find(|s| s.id == sense_id) {
            s.examples.push(x);
        }
    }

    let mut st = conn.prepare_cached(
        "SELECT sense_id, kind, word FROM relations WHERE entry_id = ?1 ORDER BY id",
    )?;
    let rows = st
        .query_map([e.id], |r| {
            Ok((
                r.get::<_, Option<i64>>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (sense_id, kind, word) in rows {
        let sense = sense_id.and_then(|id| e.senses.iter_mut().find(|s| s.id == id));
        let list = match (sense, kind.as_str()) {
            (Some(s), "antonym") => &mut s.antonyms,
            (Some(s), _) => &mut s.synonyms,
            (None, "antonym") => &mut e.antonyms,
            (None, _) => &mut e.synonyms,
        };
        list.push(word);
    }

    let mut st = conn.prepare_cached(
        "SELECT lang, word, sense, tags FROM translations WHERE entry_id = ?1 ORDER BY id",
    )?;
    e.translations = st
        .query_map([e.id], |r| {
            Ok(Translation {
                lang: r.get(0)?,
                word: r.get(1)?,
                sense: r.get(2)?,
                tags: tags(r.get(3)?),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;

    let mut st = conn.prepare_cached(
        "SELECT ipa, audio_url, tags FROM pronunciations WHERE entry_id = ?1 ORDER BY id",
    )?;
    e.pronunciations = st
        .query_map([e.id], |r| {
            Ok(Pronunciation {
                ipa: r.get(0)?,
                audio_url: r.get(1)?,
                tags: tags(r.get(2)?),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;

    if extras.thesaurus {
        let mut st = conn.prepare_cached(
            "SELECT gloss, words FROM thesaurus WHERE word_key = ?1 AND pos = ?2 ORDER BY position",
        )?;
        e.thesaurus = st
            .query_map(params![lookup_key(&e.word), e.pos], |r| {
                Ok(SynonymGroup {
                    gloss: r.get(0)?,
                    words: tags(r.get(1)?),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .filter(|g| !g.words.is_empty())
            .collect();
    }
    Ok(())
}

/// Todos os pacotes monolíngues encontrados, consultados juntos.
#[derive(Default)]
pub struct Library {
    dictionaries: Vec<Dictionary>,
}

/// Um pacote que não abriu.
#[derive(Debug, Clone)]
pub struct PackError {
    pub path: PathBuf,
    pub message: String,
}

impl Library {
    pub fn new(dictionaries: Vec<Dictionary>) -> Library {
        Library { dictionaries }
    }

    /// Abre os pacotes monolíngues de [`DictionaryPack::DEFAULT`]. Cada um é
    /// procurado nas pastas na ordem dada; vale o primeiro encontrado.
    pub fn open_dirs(dirs: &[PathBuf]) -> (Library, Vec<PackError>) {
        let mut dictionaries = Vec::new();
        let mut errors = Vec::new();
        for pack in DictionaryPack::DEFAULT
            .iter()
            .filter(|p| p.is_monolingual())
        {
            let Some(path) = dirs
                .iter()
                .map(|d| d.join(pack.file_name()))
                .find(|p| p.is_file())
            else {
                continue;
            };
            match Dictionary::open(&path) {
                Ok(d) => dictionaries.push(d),
                Err(e) => errors.push(PackError {
                    path,
                    message: e.to_string(),
                }),
            }
        }
        (Library { dictionaries }, errors)
    }

    pub fn dictionaries(&self) -> &[Dictionary] {
        &self.dictionaries
    }

    pub fn get(&self, language: Language) -> Option<&Dictionary> {
        self.dictionaries.iter().find(|d| d.language == language)
    }

    /// Consulta em todos os pacotes. Se algum achou verbetes, devolve só os
    /// que acharam (achado direto antes de achado por correção de acento);
    /// se nenhum achou, devolve os que têm sugestões (ou todos, se nenhum tiver).
    pub fn lookup(&self, text: &str) -> Result<Vec<LookupResult>> {
        let mut results = self
            .dictionaries
            .iter()
            .map(|d| d.lookup(text))
            .collect::<Result<Vec<_>>>()?;
        if results.iter().any(|r| !r.is_empty()) {
            results.retain(|r| !r.is_empty());
            results.sort_by_key(|r| {
                let direct_full = r
                    .entries
                    .iter()
                    .any(|e| e.matched == Match::Exact && !e.is_form_of);
                match (r.corrected.is_some(), direct_full) {
                    (false, true) => 0,
                    (false, false) => 1,
                    (true, _) => 2,
                }
            });
        } else if results.iter().any(|r| !r.suggestions.is_empty()) {
            // Nada achado: só os idiomas que têm "você quis dizer".
            results.retain(|r| !r.suggestions.is_empty());
        }
        Ok(results)
    }

    /// Autocompletar em todos os pacotes, intercalando os idiomas.
    pub fn complete(&self, prefix: &str, limit: usize) -> Vec<Completion> {
        let lists: Vec<(Language, Vec<String>)> = self
            .dictionaries
            .iter()
            .map(|d| (d.language, d.complete(prefix, limit)))
            .collect();
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for i in 0..limit {
            for (language, words) in &lists {
                if let Some(w) = words.get(i)
                    && seen.insert((w.clone(), *language))
                {
                    out.push(Completion {
                        word: w.clone(),
                        language: *language,
                    });
                }
            }
        }
        out.truncate(limit);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fts_terms_quotes_every_term() {
        assert_eq!(fts_terms("small rodent"), ["\"small\"", "\"rodent\""]);
        assert_eq!(fts_terms("\"x\" OR y*"), ["\"x\"", "\"OR\"", "\"y\""]);
        assert!(fts_terms("  ...  ").is_empty());
    }
}
