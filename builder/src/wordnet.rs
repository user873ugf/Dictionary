//! Sinônimos do [Open English WordNet](https://en-word.net/) (CC BY 4.0)
//! para a tabela opcional `thesaurus` do `en.sqlite`.
//!
//! O arquivo é o XML no formato WN-LMF publicado nas versões do projeto no
//! GitHub. Cada `LexicalEntry` é uma palavra + classe com os sentidos
//! (`Sense synset=...`) na ordem do WordNet (os mais comuns primeiro); cada
//! `Synset` lista os membros e traz a definição. Os sinônimos de uma palavra
//! num sentido são os outros membros do synset.

use anyhow::{Context, Result, bail};
use dict_core::lookup_key;
use dict_core::schema::EXTRAS_SQL;
use flate2::read::MultiGzDecoder;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use rusqlite::{Connection, params};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

use crate::sources::{self, Downloaded};

/// Versões tentadas, da mais nova para a mais antiga.
pub const EDITIONS: &[&str] = &["2025", "2024"];

pub fn url(edition: &str) -> String {
    format!(
        "https://github.com/globalwordnet/english-wordnet/releases/download/{edition}-edition/english-wordnet-{edition}.xml.gz"
    )
}

pub fn file_name(edition: &str) -> String {
    format!("english-wordnet-{edition}.xml.gz")
}

/// Baixa o WordNet para `downloads` (se ainda não estiver lá).
pub fn download(downloads: &Path, force: bool) -> Result<Downloaded> {
    let mut last = None;
    for edition in EDITIONS {
        if !force && let Some(d) = sources::existing_at(&downloads.join(file_name(edition))) {
            return Ok(d);
        }
        match sources::fetch(downloads, &file_name(edition), &url(edition), force) {
            Ok(d) => return Ok(d),
            Err(e) => {
                eprintln!("  WordNet {edition}: {e:#}");
                last = Some(e);
            }
        }
    }
    Err(last.unwrap_or_else(|| anyhow::anyhow!("nenhuma versão do WordNet")))
}

/// Um sentido de uma palavra: o grupo de sinônimos e a definição.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub gloss: Option<String>,
    pub words: Vec<String>,
}

/// Grupos de sinônimos por (palavra, classe do wiktextract), na ordem dos
/// sentidos do WordNet.
#[derive(Debug, Default)]
pub struct Thesaurus {
    pub words: Vec<(String, &'static str, Vec<Group>)>,
}

/// Classe do WordNet → classe do wiktextract (como em `entries.pos`).
fn pos(wn: &str) -> Option<&'static str> {
    match wn {
        "n" => Some("noun"),
        "v" => Some("verb"),
        "a" | "s" => Some("adj"),
        "r" => Some("adv"),
        _ => None,
    }
}

struct LexEntry {
    lemma: String,
    pos: &'static str,
    synsets: Vec<String>,
}

struct Synset {
    members: Vec<String>,
    gloss: Option<String>,
}

fn attr(e: &BytesStart, name: &[u8]) -> Result<Option<String>> {
    for a in e.attributes() {
        let a = a?;
        if a.key.as_ref() == name {
            return Ok(Some(a.unescape_value()?.into_owned()));
        }
    }
    Ok(None)
}

/// Lê o XML (WN-LMF), comprimido com gzip ou não.
pub fn parse_file(path: &Path) -> Result<Thesaurus> {
    let mut f =
        File::open(path).with_context(|| format!("não consegui abrir {}", path.display()))?;
    let mut magic = [0u8; 2];
    let n = f.read(&mut magic)?;
    drop(f);
    let f = BufReader::with_capacity(1 << 20, File::open(path)?);
    if n == 2 && magic == [0x1f, 0x8b] {
        parse(BufReader::with_capacity(1 << 20, MultiGzDecoder::new(f)))
    } else {
        parse(f)
    }
}

pub fn parse(input: impl BufRead) -> Result<Thesaurus> {
    let mut reader = Reader::from_reader(input);
    let mut buf = Vec::new();
    let mut entries: Vec<LexEntry> = Vec::new();
    let mut entry_index: HashMap<String, usize> = HashMap::new();
    let mut synsets: HashMap<String, Synset> = HashMap::new();
    // Onde estamos.
    let mut current_entry: Option<(String, LexEntry)> = None;
    let mut current_synset: Option<String> = None;
    let mut in_definition = false;

    loop {
        let event = reader
            .read_event_into(&mut buf)
            .context("XML do WordNet inválido")?;
        match &event {
            Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                b"LexicalEntry" => {
                    let id = attr(e, b"id")?.unwrap_or_default();
                    current_entry = Some((
                        id,
                        LexEntry {
                            lemma: String::new(),
                            pos: "",
                            synsets: Vec::new(),
                        },
                    ));
                }
                b"Lemma" => {
                    if let Some((_, le)) = current_entry.as_mut() {
                        le.lemma = attr(e, b"writtenForm")?.unwrap_or_default();
                        le.pos = attr(e, b"partOfSpeech")?
                            .as_deref()
                            .and_then(pos)
                            .unwrap_or("");
                    }
                }
                b"Sense" => {
                    if let Some((_, le)) = current_entry.as_mut()
                        && let Some(s) = attr(e, b"synset")?
                    {
                        le.synsets.push(s);
                    }
                }
                b"Synset" => {
                    let id = attr(e, b"id")?.unwrap_or_default();
                    let members = attr(e, b"members")?
                        .unwrap_or_default()
                        .split_whitespace()
                        .map(String::from)
                        .collect();
                    synsets.insert(
                        id.clone(),
                        Synset {
                            members,
                            gloss: None,
                        },
                    );
                    if matches!(event, Event::Start(_)) {
                        current_synset = Some(id);
                    }
                }
                b"Definition" if matches!(event, Event::Start(_)) => in_definition = true,
                _ => {}
            },
            Event::Text(t) if in_definition => {
                if let Some(s) = current_synset.as_ref().and_then(|id| synsets.get_mut(id)) {
                    let text = t.unescape()?;
                    s.gloss.get_or_insert_with(String::new).push_str(&text);
                }
            }
            Event::End(e) => match e.name().as_ref() {
                b"LexicalEntry" => {
                    if let Some((id, le)) = current_entry.take()
                        && !le.lemma.is_empty()
                        && !le.pos.is_empty()
                    {
                        entry_index.insert(id, entries.len());
                        entries.push(le);
                    }
                }
                b"Synset" => {
                    if let Some(s) = current_synset.take().and_then(|id| synsets.get_mut(&id))
                        && let Some(g) = s.gloss.take()
                    {
                        let g = g.split_whitespace().collect::<Vec<_>>().join(" ");
                        s.gloss = Some(g).filter(|g| !g.is_empty());
                    }
                }
                b"Definition" => in_definition = false,
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    if entries.is_empty() || synsets.is_empty() {
        bail!("o arquivo não parece o WordNet no formato WN-LMF");
    }

    // Agrupa por (palavra, classe): "good" adjetivo junta os synsets "a" e "s".
    let mut out: Vec<(String, &'static str, Vec<Group>)> = Vec::new();
    let mut seen: HashMap<(String, &'static str), usize> = HashMap::new();
    for le in &entries {
        let key = lookup_key(&le.lemma);
        let groups: Vec<Group> = le
            .synsets
            .iter()
            .filter_map(|id| synsets.get(id))
            .map(|s| {
                let mut words: Vec<String> = Vec::new();
                for m in &s.members {
                    if let Some(&i) = entry_index.get(m) {
                        let w = &entries[i].lemma;
                        if lookup_key(w) != key && !words.contains(w) {
                            words.push(w.clone());
                        }
                    }
                }
                Group {
                    gloss: s.gloss.clone(),
                    words,
                }
            })
            .filter(|g| !g.words.is_empty())
            .collect();
        if groups.is_empty() {
            continue;
        }
        match seen.get(&(key.clone(), le.pos)) {
            Some(&i) => out[i].2.extend(groups),
            None => {
                seen.insert((key.clone(), le.pos), out.len());
                out.push((key, le.pos, groups));
            }
        }
    }
    Ok(Thesaurus { words: out })
}

/// Grava os grupos na tabela `thesaurus` (apagando os que houver). Devolve
/// quantos grupos gravou.
pub fn write(conn: &mut Connection, t: &Thesaurus) -> Result<u64> {
    conn.execute_batch(EXTRAS_SQL)?;
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM thesaurus", [])?;
    let mut n = 0;
    {
        let mut st = tx.prepare(
            "INSERT INTO thesaurus (word_key, pos, position, gloss, words) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for (key, pos, groups) in &t.words {
            for (i, g) in groups.iter().enumerate() {
                st.execute(params![
                    key,
                    pos,
                    i as i64,
                    g.gloss,
                    serde_json::to_string(&g.words)?
                ])?;
                n += 1;
            }
        }
    }
    tx.execute(
        "INSERT OR REPLACE INTO meta (key, value) VALUES ('thesaurus_source', 'Open English WordNet (CC BY 4.0)')",
        [],
    )?;
    tx.commit()?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<LexicalResource>
  <Lexicon id="oewn" language="en">
    <LexicalEntry id="oewn-go-v">
      <Lemma writtenForm="go" partOfSpeech="v"/>
      <Form writtenForm="went"/>
      <Sense id="s1" synset="oewn-1-v"/>
      <Sense id="s2" synset="oewn-2-v"/>
      <Sense id="s3" synset="oewn-3-v"/>
    </LexicalEntry>
    <LexicalEntry id="oewn-travel-v">
      <Lemma writtenForm="travel" partOfSpeech="v"/>
      <Sense id="s4" synset="oewn-1-v"/>
    </LexicalEntry>
    <LexicalEntry id="oewn-move-v">
      <Lemma writtenForm="move" partOfSpeech="v"/>
      <Sense id="s5" synset="oewn-1-v"/>
    </LexicalEntry>
    <LexicalEntry id="oewn-proceed-v">
      <Lemma writtenForm="proceed" partOfSpeech="v"/>
      <Sense id="s6" synset="oewn-2-v"/>
    </LexicalEntry>
    <Synset id="oewn-1-v" members="oewn-travel-v oewn-go-v oewn-move-v" partOfSpeech="v">
      <Definition>change location; move, travel, or proceed, also metaphorically</Definition>
      <Example>How fast does your new car go?</Example>
    </Synset>
    <Synset id="oewn-2-v" members="oewn-proceed-v oewn-go-v" partOfSpeech="v">
      <Definition>follow a procedure or take a course &apos;so&apos;</Definition>
    </Synset>
    <Synset id="oewn-3-v" members="oewn-go-v" partOfSpeech="v">
      <Definition>be awarded</Definition>
    </Synset>
  </Lexicon>
</LexicalResource>"#;

    #[test]
    fn groups_synonyms_by_sense() {
        let t = parse(SAMPLE.as_bytes()).unwrap();
        let (_, pos, groups) = t.words.iter().find(|(w, _, _)| w == "go").unwrap();
        assert_eq!(*pos, "verb");
        // O synset em que "go" está sozinho não vira grupo.
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].words, ["travel", "move"]);
        assert_eq!(
            groups[0].gloss.as_deref(),
            Some("change location; move, travel, or proceed, also metaphorically")
        );
        assert_eq!(groups[1].words, ["proceed"]);
        assert_eq!(
            groups[1].gloss.as_deref(),
            Some("follow a procedure or take a course 'so'")
        );
        let (_, _, travel) = t.words.iter().find(|(w, _, _)| w == "travel").unwrap();
        assert_eq!(travel[0].words, ["go", "move"]);
    }

    #[test]
    fn writes_the_thesaurus_table() {
        let t = parse(SAMPLE.as_bytes()).unwrap();
        let mut conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);")
            .unwrap();
        let n = write(&mut conn, &t).unwrap();
        assert_eq!(n, 2 + 1 + 1 + 1);
        let words: String = conn
            .query_row(
                "SELECT words FROM thesaurus WHERE word_key = 'go' AND pos = 'verb' AND position = 0",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(words, r#"["travel","move"]"#);
    }
}
