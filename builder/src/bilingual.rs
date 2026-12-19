//! Gera o pacote bilíngue `en-pt.sqlite` (fase 4).
//!
//! 1. As traduções vêm do Wiktionary: as tabelas de tradução da edição
//!    inglesa (já no `en.sqlite`) e, no sentido inverso, as traduções para o
//!    inglês da edição portuguesa (`pt.sqlite`). Cada uma fica na classe
//!    gramatical da palavra inglesa ("anything" pronome → "qualquer coisa").
//! 2. Os corpora paralelos (Tatoeba e OPUS) são lidos par a par. Para cada
//!    par de frases, acha as palavras inglesas do vocabulário (com as
//!    flexões: "went" conta para "go") e as traduções portuguesas (com as
//!    flexões do `pt.sqlite`: "fiz" conta para "fazer"). Cada vez que uma
//!    palavra e uma tradução dela aparecem no mesmo par, a contagem sobe e,
//!    se a frase for boa de exemplo, ela vira exemplo.
//! 3. As traduções de cada verbete são gravadas da mais frequente para a
//!    menos; as que não apareceram nos corpora ficam no fim, na ordem do
//!    Wiktionary.

use crate::corpus::{self, Pair, TatoebaFiles};
use anyhow::{Context, Result, bail};
use dict_core::schema::{BILINGUAL_INDEXES_SQL, BILINGUAL_SCHEMA_SQL, BILINGUAL_SCHEMA_VERSION};
use dict_core::{Language, lookup_key};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Expressões com mais palavras que isso não são procuradas nos corpora.
pub const MAX_NGRAM: usize = 4;
/// Exemplos guardados por par (palavra, tradução).
pub const EXAMPLES_PER_PAIR: usize = 3;
/// Tamanho de uma frase de exemplo, em caracteres.
const EXAMPLE_MIN_CHARS: usize = 8;
const EXAMPLE_MAX_CHARS: usize = 110;
/// Frases maiores que isso nem são analisadas (legendas quebradas, listas).
const MAX_SENTENCE_CHARS: usize = 400;

/// Um corpus a ler, na ordem dada. Os exemplos do primeiro têm preferência,
/// então o Tatoeba (frases revisadas) vem antes do OPUS.
#[derive(Debug, Clone)]
pub enum Corpus {
    Tatoeba(TatoebaFiles),
    /// Zip do OPUS no formato Moses.
    Moses {
        name: String,
        zip: PathBuf,
    },
    /// Pares em memória (testes).
    Pairs {
        name: String,
        pairs: Vec<Pair>,
    },
}

impl Corpus {
    pub fn name(&self) -> &str {
        match self {
            Corpus::Tatoeba(_) => "Tatoeba",
            Corpus::Moses { name, .. } | Corpus::Pairs { name, .. } => name,
        }
    }
}

/// Entradas da geração.
#[derive(Debug, Clone)]
pub struct Inputs {
    pub en: PathBuf,
    /// Sem o `pt.sqlite`, faltam as traduções inversas e as flexões
    /// portuguesas (só a forma exata da tradução é contada nos corpora).
    pub pt: Option<PathBuf>,
    pub corpora: Vec<Corpus>,
}

/// Contagens de uma geração, para o resumo no terminal.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Stats {
    pub entries: u64,
    pub translations: u64,
    /// Traduções do sentido inverso (edição portuguesa) que não estavam na inglesa.
    pub reverse_translations: u64,
    /// Traduções que apareceram pelo menos uma vez nos corpora.
    pub attested: u64,
    pub examples: u64,
    pub forms: u64,
    /// Pares de frases lidos de cada corpus.
    pub pairs: Vec<(String, u64)>,
}

/// Divide em palavras minúsculas (letras e dígitos). "Don't" vira
/// `["don", "t"]` e "guarda-chuva" vira `["guarda", "chuva"]`, dos dois
/// lados (vocabulário e corpus), então as expressões continuam casando.
pub fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Chave de uma palavra ou expressão para casar com os corpora: sem o que
/// está entre parênteses ("fazer (algo)" → "fazer"), em palavras separadas
/// por espaço. `None` se ficar vazia ou longa demais.
pub fn match_key(word: &str) -> Option<String> {
    let mut clean = String::with_capacity(word.len());
    let mut depth = 0usize;
    for c in word.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => clean.push(c),
            _ => {}
        }
    }
    let t = tokens(&clean);
    if t.is_empty() || t.len() > MAX_NGRAM {
        None
    } else {
        Some(t.join(" "))
    }
}

/// Vocabulário de um lado (inglês ou português): chave → índice, e flexões
/// de uma palavra só → índices dos lemas.
#[derive(Default)]
struct Vocab {
    ids: HashMap<String, u32>,
    lemmas: HashMap<String, Vec<u32>>,
    max_ngram: usize,
}

impl Vocab {
    fn id(&mut self, key: String) -> u32 {
        let n = key.split(' ').count();
        self.max_ngram = self.max_ngram.max(n);
        let next = self.ids.len() as u32;
        *self.ids.entry(key).or_insert(next)
    }

    /// Lê `forms` (flexão → lema) de um pacote monolíngue e guarda as de
    /// uma palavra só cujo lema está no vocabulário.
    fn add_forms(&mut self, conn: &Connection) -> Result<()> {
        let mut st = conn.prepare("SELECT form_key, lemma FROM forms")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let form: String = r.get(0)?;
            let lemma: String = r.get(1)?;
            let Some(&lemma_id) = match_key(&lemma).and_then(|k| self.ids.get(&k)) else {
                continue;
            };
            let Some(form_key) = match_key(&form).filter(|k| !k.contains(' ')) else {
                continue;
            };
            if self.ids.get(&form_key) == Some(&lemma_id) {
                continue;
            }
            let list = self.lemmas.entry(form_key).or_default();
            if !list.contains(&lemma_id) {
                list.push(lemma_id);
            }
        }
        Ok(())
    }

    /// Índices do vocabulário presentes na frase já dividida em palavras.
    fn find(&self, toks: &[String], out: &mut Vec<u32>, buf: &mut String) {
        out.clear();
        for (i, t) in toks.iter().enumerate() {
            if let Some(&id) = self.ids.get(t.as_str()) {
                out.push(id);
            }
            if let Some(list) = self.lemmas.get(t.as_str()) {
                out.extend_from_slice(list);
            }
            buf.clear();
            buf.push_str(t);
            for next in toks
                .iter()
                .skip(i + 1)
                .take(self.max_ngram.saturating_sub(1))
            {
                buf.push(' ');
                buf.push_str(next);
                if let Some(&id) = self.ids.get(buf.as_str()) {
                    out.push(id);
                }
            }
        }
        out.sort_unstable();
        out.dedup();
    }
}

struct Translation {
    word: String,
    sense: Option<String>,
    tags: Option<String>,
    pt: u32,
}

struct Entry {
    word: String,
    pos: String,
    pos_title: Option<String>,
    en: u32,
    translations: Vec<Translation>,
}

#[derive(Default)]
struct PairStat {
    count: u32,
    examples: Vec<u32>,
}

struct StoredExample {
    en: String,
    pt: String,
    source: u8,
}

/// Frase boa para exemplo: tamanho razoável, começa com maiúscula (ou
/// aspas) e não tem marcas de legenda.
fn good_example(text: &str) -> bool {
    let n = text.chars().count();
    if !(EXAMPLE_MIN_CHARS..=EXAMPLE_MAX_CHARS).contains(&n) {
        return false;
    }
    let first = text.chars().next().unwrap_or(' ');
    if !(first.is_uppercase() || first == '"' || first == '“' || first == '¿' || first == '¡') {
        return false;
    }
    !text.contains(['♪', '<', '>', '{', '}', '[', ']', '#', '|', '_'])
}

struct Builder {
    entries: Vec<Entry>,
    en: Vocab,
    pt: Vocab,
    /// Para cada palavra inglesa, as traduções candidatas.
    candidates: Vec<Vec<u32>>,
    stats: HashMap<(u32, u32), PairStat>,
    examples: Vec<StoredExample>,
}

impl Builder {
    fn process(&mut self, en: &str, pt: &str, source: u8, scratch: &mut Scratch) {
        // Falas de legenda começam com travessão ("- Oi.").
        let en = en.trim_start_matches(['-', '–', ' ']).trim();
        let pt = pt.trim_start_matches(['-', '–', ' ']).trim();
        if en.is_empty() || pt.is_empty() || en.len() > MAX_SENTENCE_CHARS * 4 {
            return;
        }
        if en.chars().count() > MAX_SENTENCE_CHARS || pt.chars().count() > MAX_SENTENCE_CHARS {
            return;
        }
        let en_toks = tokens(en);
        self.en
            .find(&en_toks, &mut scratch.en_hits, &mut scratch.buf);
        if scratch.en_hits.is_empty() {
            return;
        }
        let pt_toks = tokens(pt);
        self.pt
            .find(&pt_toks, &mut scratch.pt_hits, &mut scratch.buf);
        if scratch.pt_hits.is_empty() {
            return;
        }
        let mut stored: Option<u32> = None;
        let good = good_example(en) && good_example(pt);
        for &e in &scratch.en_hits {
            for &p in &self.candidates[e as usize] {
                if scratch.pt_hits.binary_search(&p).is_err() {
                    continue;
                }
                let stat = self.stats.entry((e, p)).or_default();
                stat.count += 1;
                if good && stat.examples.len() < EXAMPLES_PER_PAIR {
                    let id = *stored.get_or_insert_with(|| {
                        self.examples.push(StoredExample {
                            en: en.to_string(),
                            pt: pt.to_string(),
                            source,
                        });
                        (self.examples.len() - 1) as u32
                    });
                    stat.examples.push(id);
                }
            }
        }
    }
}

#[derive(Default)]
struct Scratch {
    en_hits: Vec<u32>,
    pt_hits: Vec<u32>,
    buf: String,
}

fn open_ro(path: &Path) -> Result<Connection> {
    Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("não consegui abrir {}", path.display()))
}

fn check_language(conn: &Connection, path: &Path, lang: Language) -> Result<()> {
    let got: Option<String> = conn
        .query_row("SELECT value FROM meta WHERE key = 'language'", [], |r| {
            r.get(0)
        })
        .optional()?;
    if got.as_deref() != Some(lang.code()) {
        bail!(
            "{} não é o pacote {}; gere com `cargo run -p builder --release -- build {}`",
            path.display(),
            lang.code(),
            lang.code()
        );
    }
    Ok(())
}

/// Lê as traduções do `en.sqlite` (e as inversas do `pt.sqlite`).
fn load_entries(en: &Connection, pt: Option<&Connection>, stats: &mut Stats) -> Result<Builder> {
    let mut b = Builder {
        entries: Vec::new(),
        en: Vocab::default(),
        pt: Vocab::default(),
        candidates: Vec::new(),
        stats: HashMap::new(),
        examples: Vec::new(),
    };
    let mut by_id: HashMap<i64, usize> = HashMap::new();
    let mut st = en.prepare(
        "SELECT e.id, e.word, e.pos, e.pos_title, t.word, coalesce(t.sense, s.gloss), t.tags
         FROM translations t
         JOIN entries e ON e.id = t.entry_id
         LEFT JOIN senses s ON s.id = t.sense_id
         WHERE t.lang = 'pt' AND e.is_form_of = 0
         ORDER BY e.id, t.id",
    )?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let id: i64 = r.get(0)?;
        let word: String = r.get(1)?;
        let tr: String = r.get(4)?;
        let Some(en_key) = match_key(&word) else {
            continue;
        };
        let Some(pt_key) = match_key(&tr) else {
            continue;
        };
        let idx = match by_id.get(&id) {
            Some(&i) => i,
            None => {
                let en_id = b.en.id(en_key);
                b.entries.push(Entry {
                    word,
                    pos: r.get(2)?,
                    pos_title: r.get(3)?,
                    en: en_id,
                    translations: Vec::new(),
                });
                by_id.insert(id, b.entries.len() - 1);
                b.entries.len() - 1
            }
        };
        let p = b.pt.id(pt_key);
        let entry = &mut b.entries[idx];
        if entry.translations.iter().any(|t| t.pt == p) {
            continue;
        }
        entry.translations.push(Translation {
            word: tr.trim().to_string(),
            sense: r.get(5)?,
            tags: r.get(6)?,
            pt: p,
        });
    }

    // Sentido inverso: "nada" (pt.wiktionary) traduzido como "anything"
    // entra como tradução de "anything", na mesma classe gramatical.
    if let Some(pt) = pt {
        let mut find_en = en.prepare(
            "SELECT id, word, pos, pos_title FROM entries
             WHERE word = ?1 AND pos = ?2 AND is_form_of = 0 ORDER BY id LIMIT 1",
        )?;
        let mut st = pt.prepare(
            "SELECT e.word, e.pos, t.word FROM translations t
             JOIN entries e ON e.id = t.entry_id
             WHERE t.lang = 'en' AND e.is_form_of = 0
             ORDER BY t.id",
        )?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let pt_word: String = r.get(0)?;
            let pos: String = r.get(1)?;
            let en_word: String = r.get(2)?;
            let en_word = en_word.trim();
            let (Some(pt_key), Some(en_key)) = (match_key(&pt_word), match_key(en_word)) else {
                continue;
            };
            let Some((id, word, pos, pos_title)) = find_en
                .query_row(params![en_word, pos], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                    ))
                })
                .optional()?
            else {
                continue;
            };
            let idx = match by_id.get(&id) {
                Some(&i) => i,
                None => {
                    let en_id = b.en.id(en_key);
                    b.entries.push(Entry {
                        word,
                        pos,
                        pos_title,
                        en: en_id,
                        translations: Vec::new(),
                    });
                    by_id.insert(id, b.entries.len() - 1);
                    b.entries.len() - 1
                }
            };
            let p = b.pt.id(pt_key);
            let entry = &mut b.entries[idx];
            if entry.translations.iter().any(|t| t.pt == p) {
                continue;
            }
            entry.translations.push(Translation {
                word: pt_word.trim().to_string(),
                sense: None,
                tags: None,
                pt: p,
            });
            stats.reverse_translations += 1;
        }
    }

    b.candidates = vec![Vec::new(); b.en.ids.len()];
    for e in &b.entries {
        let list = &mut b.candidates[e.en as usize];
        for t in &e.translations {
            if !list.contains(&t.pt) {
                list.push(t.pt);
            }
        }
    }
    Ok(b)
}

/// Gera `out` (normalmente `en-pt.sqlite`). Escreve num temporário ao lado
/// e só troca no fim.
pub fn build(inputs: &Inputs, out: &Path) -> Result<Stats> {
    let start = Instant::now();
    let en = open_ro(&inputs.en)?;
    check_language(&en, &inputs.en, Language::En)?;
    let pt = match &inputs.pt {
        Some(p) => {
            let c = open_ro(p)?;
            check_language(&c, p, Language::Pt)?;
            Some(c)
        }
        None => None,
    };

    let mut stats = Stats::default();
    println!("  lendo as traduções do Wiktionary...");
    let mut b = load_entries(&en, pt.as_ref(), &mut stats)?;
    b.en.add_forms(&en)?;
    if let Some(pt) = &pt {
        b.pt.add_forms(pt)?;
    }
    println!(
        "  {} verbetes com tradução, {} palavras inglesas, {} traduções diferentes ({:.0} s)",
        b.entries.len(),
        b.en.ids.len(),
        b.pt.ids.len(),
        start.elapsed().as_secs_f64()
    );

    let mut scratch = Scratch::default();
    for (source, corpus) in inputs.corpora.iter().enumerate() {
        let t = Instant::now();
        let source = source as u8;
        println!("  lendo o corpus {}...", corpus.name());
        let mut n = 0u64;
        let report = |n: u64| {
            if n.is_multiple_of(2_000_000) {
                println!(
                    "    {} milhões de pares ({:.0} s)",
                    n / 1_000_000,
                    t.elapsed().as_secs_f64()
                );
            }
        };
        match corpus {
            Corpus::Tatoeba(files) => {
                for p in corpus::tatoeba_pairs(files)? {
                    b.process(&p.en, &p.pt, source, &mut scratch);
                    n += 1;
                }
            }
            Corpus::Pairs { pairs, .. } => {
                for p in pairs {
                    b.process(&p.en, &p.pt, source, &mut scratch);
                    n += 1;
                }
            }
            Corpus::Moses { zip, .. } => {
                corpus::for_each_moses_pair(zip, |en, pt| {
                    b.process(en, pt, source, &mut scratch);
                    n += 1;
                    report(n);
                })?;
            }
        }
        println!("    {n} pares lidos em {:.0} s", t.elapsed().as_secs_f64());
        stats.pairs.push((corpus.name().to_string(), n));
    }

    let tmp = out.with_extension("sqlite.tmp");
    let _ = fs::remove_file(&tmp);
    if let Some(dir) = out.parent() {
        fs::create_dir_all(dir)?;
    }
    {
        let mut conn = Connection::open(&tmp)?;
        write(&mut conn, &b, inputs, &mut stats)?;
        conn.close().map_err(|(_, e)| e)?;
    }
    let _ = fs::remove_file(out);
    fs::rename(&tmp, out).with_context(|| format!("não consegui gravar {}", out.display()))?;
    Ok(stats)
}

fn write(conn: &mut Connection, b: &Builder, inputs: &Inputs, stats: &mut Stats) -> Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = OFF;
         PRAGMA synchronous = OFF;
         PRAGMA cache_size = -200000;",
    )?;
    conn.execute_batch(BILINGUAL_SCHEMA_SQL)?;
    let corpus_names: Vec<&str> = inputs.corpora.iter().map(|c| c.name()).collect();
    let tx = conn.transaction()?;
    {
        let mut ins_entry = tx.prepare(
            "INSERT INTO entries (word, word_key, pos, pos_title, freq) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        let mut ins_tr = tx.prepare(
            "INSERT INTO translations (entry_id, position, word, sense, tags, freq)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        let mut ins_ex = tx.prepare(
            "INSERT INTO examples (word_key, translation, text, translated, source)
             VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        let mut examples_done: HashSet<(String, String)> = HashSet::new();

        for e in &b.entries {
            let mut ranked: Vec<(&Translation, u32)> = e
                .translations
                .iter()
                .map(|t| {
                    let n = b.stats.get(&(e.en, t.pt)).map_or(0, |s| s.count);
                    (t, n)
                })
                .collect();
            // Estável: empates (e as que não apareceram) ficam na ordem do Wiktionary.
            ranked.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
            let total: u64 = ranked.iter().map(|&(_, n)| n as u64).sum();
            let word_key = lookup_key(&e.word);
            ins_entry.execute(params![
                e.word,
                word_key,
                e.pos,
                e.pos_title,
                total.min(i64::MAX as u64) as i64
            ])?;
            let entry_id = tx.last_insert_rowid();
            stats.entries += 1;
            for (pos, (t, n)) in ranked.iter().enumerate() {
                ins_tr.execute(params![entry_id, pos as i64, t.word, t.sense, t.tags, *n])?;
                stats.translations += 1;
                if *n == 0 {
                    continue;
                }
                stats.attested += 1;
                if !examples_done.insert((word_key.clone(), t.word.clone())) {
                    continue;
                }
                let Some(stat) = b.stats.get(&(e.en, t.pt)) else {
                    continue;
                };
                for &x in &stat.examples {
                    let x = &b.examples[x as usize];
                    ins_ex.execute(params![
                        word_key,
                        t.word,
                        x.en,
                        x.pt,
                        corpus_names.get(x.source as usize).copied()
                    ])?;
                    stats.examples += 1;
                }
            }
        }
    }

    println!("  copiando as flexões do en.sqlite...");
    tx.execute(
        "ATTACH DATABASE ?1 AS src",
        [inputs.en.to_string_lossy().as_ref()],
    )?;
    tx.execute_batch(BILINGUAL_INDEXES_SQL)?;
    tx.execute(
        "INSERT OR IGNORE INTO forms (form_key, form, lemma, pos, tags)
         SELECT f.form_key, f.form, f.lemma, f.pos, f.tags FROM src.forms f
         WHERE EXISTS (SELECT 1 FROM main.entries e WHERE e.word = f.lemma)",
        [],
    )?;
    stats.forms = tx.query_row("SELECT count(*) FROM forms", [], |r| r.get::<_, i64>(0))? as u64;
    let en_source: String = tx
        .query_row(
            "SELECT value FROM src.meta WHERE key = 'source_url'",
            [],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or_default();

    let built_at = tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%SZ','now')", [], |r| {
        r.get::<_, String>(0)
    })?;
    let mut sources = vec!["Wiktionary via kaikki.org (wiktextract)".to_string()];
    sources.extend(inputs.corpora.iter().map(|c| match c {
        Corpus::Tatoeba(_) => "Tatoeba (tatoeba.org)".to_string(),
        Corpus::Moses { name, .. } => format!("{name} (OPUS, opus.nlpl.eu)"),
        Corpus::Pairs { name, .. } => name.clone(),
    }));
    let meta: [(&str, String); 11] = [
        ("schema_version", BILINGUAL_SCHEMA_VERSION.to_string()),
        ("kind", "bilingual".into()),
        ("source_language", Language::En.code().into()),
        ("target_language", Language::Pt.code().into()),
        ("source", sources.join("; ")),
        ("source_url", en_source),
        (
            "license",
            "Wiktionary CC BY-SA 4.0; Tatoeba CC BY 2.0 FR; OPUS conforme cada corpus".into(),
        ),
        ("built_at", built_at),
        ("builder_version", env!("CARGO_PKG_VERSION").into()),
        ("entries", stats.entries.to_string()),
        (
            "corpus_pairs",
            stats
                .pairs
                .iter()
                .map(|(n, c)| format!("{n}={c}"))
                .collect::<Vec<_>>()
                .join(","),
        ),
    ];
    for (k, v) in meta {
        tx.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)",
            params![k, v],
        )?;
    }
    tx.commit()?;
    conn.execute_batch("DETACH DATABASE src; ANALYZE;")?;
    Ok(())
}

/// Uma checagem do pacote bilíngue.
#[derive(Debug, Clone, Copy)]
pub enum Check {
    /// O verbete tem essa tradução.
    Translation {
        word: &'static str,
        pos: &'static str,
        text: &'static str,
    },
    /// A tradução está entre as `top` primeiras do verbete.
    Ranked {
        word: &'static str,
        pos: &'static str,
        text: &'static str,
        top: usize,
    },
    /// O par (palavra, tradução) tem frase de exemplo.
    Example {
        word: &'static str,
        text: &'static str,
    },
    /// A flexão leva ao lema.
    Form {
        form: &'static str,
        lemma: &'static str,
    },
}

impl Check {
    pub fn describe(&self) -> String {
        match self {
            Check::Translation { word, pos, text } => {
                format!("\"{word}\" ({pos}) traduz como \"{text}\"")
            }
            Check::Ranked {
                word,
                pos,
                text,
                top,
            } => format!("\"{text}\" entre as {top} primeiras traduções de \"{word}\" ({pos})"),
            Check::Example { word, text } => format!("exemplo de \"{word}\" → \"{text}\""),
            Check::Form { form, lemma } => format!("flexão \"{form}\" → \"{lemma}\""),
        }
    }

    fn passes(&self, conn: &Connection) -> rusqlite::Result<bool> {
        let exists = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> rusqlite::Result<bool> {
            Ok(conn.query_row(sql, p, |_| Ok(())).optional()?.is_some())
        };
        match *self {
            Check::Translation { word, pos, text } => exists(
                "SELECT 1 FROM translations t JOIN entries e ON e.id = t.entry_id
                 WHERE e.word = ?1 AND e.pos = ?2 AND t.word = ?3",
                params![word, pos, text],
            ),
            Check::Ranked {
                word,
                pos,
                text,
                top,
            } => exists(
                "SELECT 1 FROM translations t JOIN entries e ON e.id = t.entry_id
                 WHERE e.word = ?1 AND e.pos = ?2 AND t.word = ?3 AND t.position < ?4 AND t.freq > 0",
                params![word, pos, text, top as i64],
            ),
            Check::Example { word, text } => exists(
                "SELECT 1 FROM examples WHERE word_key = ?1 AND translation = ?2",
                params![word, text],
            ),
            Check::Form { form, lemma } => exists(
                "SELECT 1 FROM forms WHERE form_key = ?1 AND lemma = ?2",
                params![form, lemma],
            ),
        }
    }
}

/// O critério da fase 4: "anything" mostra pronome: nada, qualquer coisa,
/// algo, com exemplos. `full` inclui o que só vale com os corpora completos
/// (a ordem por frequência e os exemplos).
pub fn known_words(full: bool) -> Vec<Check> {
    use Check::*;
    let mut list = vec![
        Translation {
            word: "anything",
            pos: "pron",
            text: "qualquer coisa",
        },
        Translation {
            word: "anything",
            pos: "pron",
            text: "nada",
        },
        Translation {
            word: "anything",
            pos: "pron",
            text: "algo",
        },
        Translation {
            word: "go",
            pos: "verb",
            text: "ir",
        },
        Form {
            form: "went",
            lemma: "go",
        },
    ];
    if full {
        list.extend([
            Ranked {
                word: "anything",
                pos: "pron",
                text: "nada",
                top: 4,
            },
            Ranked {
                word: "anything",
                pos: "pron",
                text: "qualquer coisa",
                top: 4,
            },
            Ranked {
                word: "go",
                pos: "verb",
                text: "ir",
                top: 3,
            },
            Example {
                word: "anything",
                text: "nada",
            },
            Example {
                word: "go",
                text: "ir",
            },
        ]);
    }
    list
}

/// Roda as checagens do pacote bilíngue.
pub fn validate(conn: &Connection, full: bool) -> Result<Vec<crate::validate::Outcome>> {
    let meta = |key: &str| -> rusqlite::Result<Option<String>> {
        conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()
    };
    let mut out = vec![crate::validate::Outcome {
        description: format!("pacote bilíngue, esquema versão {BILINGUAL_SCHEMA_VERSION}"),
        ok: meta("kind")?.as_deref() == Some("bilingual")
            && meta("schema_version")?.as_deref() == Some(&BILINGUAL_SCHEMA_VERSION.to_string()),
    }];
    if full {
        let n = conn.query_row("SELECT count(*) FROM entries", [], |r| r.get::<_, i64>(0))?;
        out.push(crate::validate::Outcome {
            description: format!("pelo menos 20000 verbetes com tradução (tem {n})"),
            ok: n >= 20_000,
        });
    }
    for c in known_words(full) {
        out.push(crate::validate::Outcome {
            description: c.describe(),
            ok: c.passes(conn)?,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_split_apostrophes_and_hyphens() {
        assert_eq!(tokens("Don't go!"), ["don", "t", "go"]);
        assert_eq!(tokens("Guarda-Chuva, já."), ["guarda", "chuva", "já"]);
    }

    #[test]
    fn match_key_drops_parentheses() {
        assert_eq!(match_key("fazer (algo)").as_deref(), Some("fazer"));
        assert_eq!(
            match_key("Qualquer coisa").as_deref(),
            Some("qualquer coisa")
        );
        assert_eq!(match_key("(algo)"), None);
        assert_eq!(match_key("a b c d e"), None);
    }

    #[test]
    fn example_filter() {
        assert!(good_example("I didn't hear anything."));
        assert!(!good_example("- I didn't hear anything."));
        assert!(!good_example("ok"));
        assert!(!good_example("♪ Anything goes ♪"));
    }
}
