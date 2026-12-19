//! Converte o JSONL do kaikki num pacote SQLite com o esquema de
//! [`dict_core::schema`].

use crate::kaikki::{Entry, Related, Sense, Translation, sense_position};
use anyhow::{Context, Result};
use dict_core::schema::{EXTRAS_SQL, INDEXES_SQL, SCHEMA_SQL, SCHEMA_VERSION};
use dict_core::{Language, lookup_key};
use flate2::read::MultiGzDecoder;
use rusqlite::{Connection, Statement, params};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::time::Instant;

/// Exemplos guardados por acepção. As citações da edição inglesa são longas
/// e numerosas; poucas bastam para o popup e mantêm o pacote pequeno.
pub const MAX_EXAMPLES_PER_SENSE: usize = 3;
/// Exemplos maiores que isso (em caracteres) são descartados.
pub const MAX_EXAMPLE_CHARS: usize = 400;

/// Classes que não entram: nomes próprios (centenas de milhares de lugares
/// e pessoas na edição inglesa) e caracteres/símbolos soltos.
const SKIPPED_POS: &[&str] = &["name", "character", "symbol", "punct", "romanization"];

/// Formas com estas tags não são flexões da palavra.
const SKIPPED_FORM_TAGS: &[&str] = &[
    "canonical",
    "table-tags",
    "inflection-template",
    "class",
    "romanization",
    "auxiliary",
    "error-unknown-tag",
];

/// Informações gravadas na tabela `meta`.
#[derive(Debug, Clone, Default)]
pub struct SourceInfo {
    pub url: String,
    pub last_modified: Option<String>,
}

/// Contagens de uma geração, para o resumo no terminal.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub lines: u64,
    pub bad_lines: u64,
    pub entries: u64,
    pub senses: u64,
    pub examples: u64,
    pub translations: u64,
    pub relations: u64,
    pub pronunciations: u64,
    pub forms: u64,
    /// Linhas da tabela `verb_forms` (conjugação completa).
    pub verb_forms: u64,
}

/// Abre um JSONL, comprimido com gzip ou não (decide pelos primeiros bytes).
pub fn open_jsonl(path: &Path) -> Result<Box<dyn BufRead>> {
    let mut f =
        File::open(path).with_context(|| format!("não consegui abrir {}", path.display()))?;
    let mut magic = [0u8; 2];
    let n = f.read(&mut magic)?;
    drop(f);
    let f = File::open(path)?;
    const BUF: usize = 1 << 20;
    if n == 2 && magic == [0x1f, 0x8b] {
        Ok(Box::new(BufReader::with_capacity(
            BUF,
            MultiGzDecoder::new(BufReader::with_capacity(BUF, f)),
        )))
    } else {
        Ok(Box::new(BufReader::with_capacity(BUF, f)))
    }
}

/// Gera `out` a partir do JSONL em `input`. Escreve num arquivo temporário
/// ao lado e só troca no fim, para um erro não deixar um pacote pela metade.
pub fn build(input: &Path, out: &Path, lang: Language, source: &SourceInfo) -> Result<Stats> {
    let tmp = out.with_extension("sqlite.tmp");
    let _ = fs::remove_file(&tmp);
    if let Some(dir) = out.parent() {
        fs::create_dir_all(dir)?;
    }
    let stats = {
        let mut conn = Connection::open(&tmp)?;
        let stats = fill(&mut conn, open_jsonl(input)?, lang, source)?;
        conn.close().map_err(|(_, e)| e)?;
        stats
    };
    let _ = fs::remove_file(out);
    fs::rename(&tmp, out).with_context(|| format!("não consegui gravar {}", out.display()))?;
    Ok(stats)
}

/// Carrega as linhas JSONL numa conexão vazia.
pub fn fill(
    conn: &mut Connection,
    reader: impl BufRead,
    lang: Language,
    source: &SourceInfo,
) -> Result<Stats> {
    conn.execute_batch(
        "PRAGMA journal_mode = OFF;
         PRAGMA synchronous = OFF;
         PRAGMA temp_store = FILE;
         PRAGMA cache_size = -200000;",
    )?;
    conn.execute_batch(SCHEMA_SQL)?;
    conn.execute_batch(EXTRAS_SQL)?;
    conn.execute_batch(
        "CREATE TEMP TABLE forms_raw (form_key TEXT NOT NULL, form TEXT NOT NULL, lemma TEXT NOT NULL, pos TEXT NOT NULL, tags TEXT);",
    )?;

    let targets: Vec<&str> = Language::ALL
        .iter()
        .filter(|&&l| l != lang)
        .map(|l| l.code())
        .collect();
    let mut stats = Stats::default();
    let start = Instant::now();

    let tx = conn.transaction()?;
    {
        let mut w = Writer::new(&tx, lang.code(), &targets)?;
        for line in reader.lines() {
            let line = line.context("erro lendo o dump")?;
            stats.lines += 1;
            if stats.lines.is_multiple_of(500_000) {
                println!(
                    "  {} linhas lidas, {} verbetes ({:.0} s)",
                    stats.lines,
                    w.stats.entries,
                    start.elapsed().as_secs_f64()
                );
            }
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            // Filtro barato antes do parse: descarta quase todo o resto de um
            // dump com todos os idiomas. Uma linha de outro idioma que cite o
            // código (numa tradução, por exemplo) passa, e o parse completo
            // abaixo a descarta pelo `lang_code` do verbete.
            if !mentions_lang(line, lang.code()) {
                continue;
            }
            match serde_json::from_str::<Entry>(line) {
                Ok(entry) => w.add(&entry)?,
                Err(_) => stats.bad_lines += 1,
            }
        }
        let s = w.stats;
        stats = Stats {
            lines: stats.lines,
            bad_lines: stats.bad_lines,
            ..s
        };
    }

    println!("  criando índices e a tabela de flexões...");
    tx.execute_batch(INDEXES_SQL)?;
    // Só entram flexões cujo lema existe como verbete de verdade; isso
    // descarta remissões quebradas do Wiktionary.
    tx.execute(
        "INSERT OR IGNORE INTO forms (form_key, form, lemma, pos, tags)
         SELECT r.form_key, r.form, r.lemma, r.pos, r.tags
         FROM temp.forms_raw r
         WHERE EXISTS (SELECT 1 FROM entries e WHERE e.word = r.lemma AND e.is_form_of = 0)",
        [],
    )?;
    tx.execute_batch("DROP TABLE temp.forms_raw;")?;
    stats.forms = tx.query_row("SELECT count(*) FROM forms", [], |r| r.get::<_, i64>(0))? as u64;

    let built_at = tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ','now')", [], |r| {
        r.get::<_, String>(0)
    })?;
    let meta: [(&str, String); 9] = [
        ("schema_version", SCHEMA_VERSION.to_string()),
        ("language", lang.code().to_string()),
        ("source", "Wiktionary via kaikki.org (wiktextract)".into()),
        ("source_url", source.url.clone()),
        (
            "source_last_modified",
            source.last_modified.clone().unwrap_or_default(),
        ),
        ("license", "CC BY-SA 4.0".into()),
        ("built_at", built_at),
        ("builder_version", env!("CARGO_PKG_VERSION").into()),
        ("entries", stats.entries.to_string()),
    ];
    for (k, v) in meta {
        tx.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)",
            params![k, v],
        )?;
    }
    tx.execute(
        "INSERT INTO senses_fts (senses_fts) VALUES ('optimize')",
        [],
    )?;
    tx.commit()?;
    conn.execute_batch("ANALYZE;")?;
    Ok(stats)
}

const VERB_FORM_SQL: &str =
    "INSERT INTO verb_forms (lemma, position, form, tags) VALUES (?1, ?2, ?3, ?4)";

/// Grava a conjugação de um verbo na tabela `verb_forms`, na ordem do
/// Wiktionary. Diferente de `forms`, guarda as formas repetidas e as iguais
/// ao infinitivo, para a interface montar a tabela inteira. Devolve quantas
/// formas gravou.
fn add_verb_forms(st: &mut Statement, e: &Entry) -> Result<u64> {
    if e.pos != "verb" {
        return Ok(0);
    }
    let word = e.word.trim();
    let mut seen = HashSet::new();
    let mut n = 0;
    for f in &e.forms {
        let form = f.form.trim();
        if form.is_empty()
            || form.starts_with('-')
            || f.tags
                .iter()
                .any(|t| SKIPPED_FORM_TAGS.contains(&t.as_str()))
        {
            continue;
        }
        let tags = tags_json(&f.tags, &f.raw_tags);
        if !seen.insert((form, tags.clone())) {
            continue;
        }
        st.execute(params![word, n as i64, form, tags])?;
        n += 1;
    }
    Ok(n)
}

/// Acrescenta a tabela `verb_forms` a um pacote já gerado, relendo o dump
/// (só as linhas de verbos). Apaga a conjugação que já houver.
pub fn upgrade_verb_forms(
    conn: &mut Connection,
    reader: impl BufRead,
    lang: Language,
) -> Result<u64> {
    conn.execute_batch(EXTRAS_SQL)?;
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM verb_forms", [])?;
    let mut n = 0;
    {
        let mut st = tx.prepare(VERB_FORM_SQL)?;
        for line in reader.lines() {
            let line = line.context("erro lendo o dump")?;
            let line = line.trim();
            // Filtros baratos antes do parse.
            if !line.contains("\"verb\"") || !mentions_lang(line, lang.code()) {
                continue;
            }
            let Ok(e) = serde_json::from_str::<Entry>(line) else {
                continue;
            };
            if e.lang_code != lang.code() || e.senses.iter().all(|s| s.is_form_of()) {
                continue;
            }
            n += add_verb_forms(&mut st, &e)?;
        }
    }
    tx.commit()?;
    Ok(n)
}

/// A linha tem `"lang_code": "<código>"` (com ou sem espaço)?
fn mentions_lang(line: &str, code: &str) -> bool {
    line.match_indices("\"lang_code\":").any(|(i, m)| {
        let rest = line[i + m.len()..].trim_start();
        rest.strip_prefix('"')
            .and_then(|r| r.strip_prefix(code))
            .is_some_and(|r| r.starts_with('"'))
    })
}

fn tags_json(tags: &[String], raw: &[String]) -> Option<String> {
    let all: Vec<&str> = tags
        .iter()
        .chain(raw)
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .collect();
    if all.is_empty() {
        None
    } else {
        serde_json::to_string(&all).ok()
    }
}

struct Writer<'c> {
    conn: &'c Connection,
    lang: &'c str,
    targets: &'c [&'c str],
    entry: Statement<'c>,
    sense: Statement<'c>,
    example: Statement<'c>,
    translation: Statement<'c>,
    relation: Statement<'c>,
    pron: Statement<'c>,
    form_raw: Statement<'c>,
    verb_form: Statement<'c>,
    fts: Statement<'c>,
    stats: Stats,
}

impl<'c> Writer<'c> {
    fn new(conn: &'c Connection, lang: &'c str, targets: &'c [&'c str]) -> Result<Self> {
        Ok(Writer {
            conn,
            lang,
            targets,
            entry: conn.prepare(
                "INSERT INTO entries (word, word_key, pos, pos_title, etymology, tags, is_form_of)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?,
            sense: conn.prepare(
                "INSERT INTO senses (entry_id, position, gloss, tags, form_of) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?,
            example: conn.prepare(
                "INSERT INTO examples (sense_id, text, translation, source) VALUES (?1, ?2, ?3, ?4)",
            )?,
            translation: conn.prepare(
                "INSERT INTO translations (entry_id, sense_id, sense, lang, word, tags)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?,
            relation: conn.prepare(
                "INSERT INTO relations (entry_id, sense_id, kind, word) VALUES (?1, ?2, ?3, ?4)",
            )?,
            pron: conn.prepare(
                "INSERT INTO pronunciations (entry_id, ipa, audio_url, tags) VALUES (?1, ?2, ?3, ?4)",
            )?,
            // A chave é calculada em Rust: o `lower()` do SQLite só converte ASCII.
            form_raw: conn.prepare(
                "INSERT INTO temp.forms_raw (form_key, form, lemma, pos, tags) VALUES (?1, ?2, ?3, ?4, ?5)",
            )?,
            verb_form: conn.prepare(VERB_FORM_SQL)?,
            fts: conn.prepare("INSERT INTO senses_fts (rowid, gloss, examples) VALUES (?1, ?2, ?3)")?,
            stats: Stats::default(),
        })
    }

    fn add(&mut self, e: &Entry) -> Result<()> {
        let word = e.word.trim();
        if word.is_empty() || e.lang_code != self.lang || SKIPPED_POS.contains(&e.pos.as_str()) {
            return Ok(());
        }
        let senses: Vec<(&Sense, &str)> = e
            .senses
            .iter()
            .filter_map(|s| s.gloss().map(|g| (s, g)))
            .collect();
        if senses.is_empty() {
            return Ok(());
        }
        let is_form_of = senses.iter().all(|(s, _)| s.is_form_of());

        self.entry.execute(params![
            word,
            lookup_key(word),
            e.pos,
            e.pos_title,
            e.etymology(),
            tags_json(&e.tags, &e.raw_tags),
            is_form_of
        ])?;
        let entry_id = self.conn.last_insert_rowid();
        self.stats.entries += 1;

        let mut sense_ids = Vec::with_capacity(senses.len());
        for (pos, (s, gloss)) in senses.iter().enumerate() {
            let form_of: Vec<&str> = s
                .form_of
                .iter()
                .map(|f| f.word.trim())
                .filter(|w| !w.is_empty())
                .collect();
            let form_of_json = if form_of.is_empty() {
                None
            } else {
                serde_json::to_string(&form_of).ok()
            };
            let sense_tags: Vec<String> =
                s.tags.iter().filter(|t| *t != "form-of").cloned().collect();
            self.sense.execute(params![
                entry_id,
                pos as i64,
                gloss,
                tags_json(&sense_tags, &s.raw_tags),
                form_of_json
            ])?;
            let sense_id = self.conn.last_insert_rowid();
            sense_ids.push(sense_id);
            self.stats.senses += 1;

            let examples = self.add_examples(sense_id, s)?;
            self.fts
                .execute(params![sense_id, gloss, examples.join("\n")])?;

            for lemma in &form_of {
                if *lemma != word {
                    self.form_raw.execute(params![
                        lookup_key(word),
                        word,
                        lemma,
                        e.pos,
                        tags_json(&sense_tags, &[])
                    ])?;
                }
            }
            self.add_relations(entry_id, Some(sense_id), &s.synonyms, &s.antonyms, &[])?;
            self.add_translations(entry_id, Some(sense_id), &s.translations, &[])?;
        }

        self.add_relations(entry_id, None, &e.synonyms, &e.antonyms, &sense_ids)?;
        self.add_translations(entry_id, None, &e.translations, &sense_ids)?;
        self.add_pronunciations(entry_id, e)?;

        if !is_form_of {
            self.stats.verb_forms += add_verb_forms(&mut self.verb_form, e)?;
        }

        for f in &e.forms {
            let form = f.form.trim();
            if form.is_empty() || form == word || form.starts_with('-') {
                continue;
            }
            if f.tags
                .iter()
                .any(|t| SKIPPED_FORM_TAGS.contains(&t.as_str()))
            {
                continue;
            }
            self.form_raw.execute(params![
                lookup_key(form),
                form,
                word,
                e.pos,
                tags_json(&f.tags, &f.raw_tags)
            ])?;
        }
        Ok(())
    }

    /// Grava até [`MAX_EXAMPLES_PER_SENSE`] exemplos, frases de uso antes de
    /// citações, e devolve os textos para o índice FTS.
    fn add_examples(&mut self, sense_id: i64, s: &Sense) -> Result<Vec<String>> {
        let mut picked: Vec<_> = s
            .examples
            .iter()
            .filter(|x| {
                let t = x.text.trim();
                !t.is_empty() && t.chars().count() <= MAX_EXAMPLE_CHARS
            })
            .collect();
        picked.sort_by_key(|x| x.kind.as_deref() == Some("quotation"));
        picked.truncate(MAX_EXAMPLES_PER_SENSE);
        let mut texts = Vec::with_capacity(picked.len());
        for x in picked {
            let translation = x.translation.as_deref().or(x.english.as_deref());
            let source = x.reference.as_deref().filter(|r| r.trim().len() > 1);
            self.example
                .execute(params![sense_id, x.text.trim(), translation, source])?;
            self.stats.examples += 1;
            texts.push(x.text.trim().to_string());
        }
        Ok(texts)
    }

    /// Sinônimos e antônimos. Os da edição portuguesa ficam no verbete e
    /// podem apontar a acepção por `sense_index`.
    fn add_relations(
        &mut self,
        entry_id: i64,
        sense_id: Option<i64>,
        synonyms: &[Related],
        antonyms: &[Related],
        sense_ids: &[i64],
    ) -> Result<()> {
        let mut seen = HashSet::new();
        for (kind, list) in [("synonym", synonyms), ("antonym", antonyms)] {
            for r in list {
                let w = r.word.trim();
                if w.is_empty() || !seen.insert((kind, w)) {
                    continue;
                }
                let sid = sense_id.or_else(|| {
                    sense_position(&r.sense_index).and_then(|i| sense_ids.get(i).copied())
                });
                self.relation.execute(params![entry_id, sid, kind, w])?;
                self.stats.relations += 1;
            }
        }
        Ok(())
    }

    /// Traduções para os outros idiomas do app (para `en`, só `pt`).
    fn add_translations(
        &mut self,
        entry_id: i64,
        sense_id: Option<i64>,
        list: &[Translation],
        sense_ids: &[i64],
    ) -> Result<()> {
        let mut seen = HashSet::new();
        for t in list {
            let (Some(lang), Some(word)) = (t.lang(), t.word.as_deref()) else {
                continue;
            };
            let word = word.trim();
            if word.is_empty() || !self.targets.contains(&lang) {
                continue;
            }
            let sense = t.sense.as_deref().map(str::trim).filter(|s| !s.is_empty());
            if !seen.insert((lang, word, sense)) {
                continue;
            }
            let sid = sense_id
                .or_else(|| sense_position(&t.sense_index).and_then(|i| sense_ids.get(i).copied()));
            self.translation.execute(params![
                entry_id,
                sid,
                sense,
                lang,
                word,
                tags_json(&t.tags, &t.raw_tags)
            ])?;
            self.stats.translations += 1;
        }
        Ok(())
    }

    fn add_pronunciations(&mut self, entry_id: i64, e: &Entry) -> Result<()> {
        let mut seen = HashSet::new();
        for s in &e.sounds {
            // A edição portuguesa repete cada IPA em X-SAMPA.
            if s.tags.iter().any(|t| t == "X-SAMPA") {
                continue;
            }
            let ipa = s.ipa.as_deref().map(str::trim).filter(|i| !i.is_empty());
            // MP3 toca em qualquer WebView; OGG fica de reserva.
            let audio = s
                .mp3_url
                .as_deref()
                .or(s.ogg_url.as_deref())
                .filter(|u| u.starts_with("http"));
            if ipa.is_none() && audio.is_none() {
                continue;
            }
            if !seen.insert((ipa, audio)) {
                continue;
            }
            let tags: Vec<String> = s.tags.iter().filter(|t| *t != "IPA").cloned().collect();
            self.pron
                .execute(params![entry_id, ipa, audio, tags_json(&tags, &s.raw_tags)])?;
            self.stats.pronunciations += 1;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lang_filter_matches_both_json_spacings() {
        assert!(mentions_lang(r#"{"word":"a","lang_code":"pt"}"#, "pt"));
        assert!(mentions_lang(r#"{"word": "a", "lang_code": "pt"}"#, "pt"));
        assert!(!mentions_lang(r#"{"word":"a","lang_code":"pt-br"}"#, "pt"));
        assert!(!mentions_lang(r#"{"word":"a","lang_code":"en"}"#, "pt"));
        assert!(mentions_lang(
            r#"{"lang_code":"fr","translations":[{"lang_code":"pt"}]}"#,
            "pt"
        ));
    }
}
