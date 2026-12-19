//! Índice de palavras em `fst` para autocompletar e corrigir erros de
//! digitação.
//!
//! O índice é um mapa ordenado de todas as chaves de busca de um pacote
//! (verbetes e flexões) para uma nota de relevância: o número de acepções
//! dos verbetes "de verdade" com essa chave (flexões e remissões valem 0).
//! Palavras com mais acepções costumam ser as mais comuns, então a nota
//! serve para ordenar sugestões sem uma lista de frequência.
//!
//! Um segundo conjunto guarda as chaves com acento pela forma sem acento
//! (`"acao\0ação"`), para achar "ação" quando se digita "acao" (o
//! Levenshtein sozinho não pega: são 2 edições numa palavra curta).
//!
//! Gerar o índice de `en.sqlite` leva alguns segundos, então ele é gravado
//! em dois arquivos ao lado do pacote ([`cache_path`]) e só é refeito quando
//! o pacote fica mais novo que eles.

use crate::Result;
use crate::fold::{edit_distance, fold};
use fst::automaton::{Levenshtein, Str};
use fst::{Automaton, IntoStreamer, Map, MapBuilder, Set, Streamer};
use rusqlite::Connection;
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fs;
use std::path::{Path, PathBuf};

/// Quantas chaves o autocompletar olha no máximo (prefixos de uma letra
/// casam com centenas de milhares de palavras).
const MAX_PREFIX_SCAN: usize = 300_000;

/// Uma palavra parecida com a digitada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suggestion {
    pub word: String,
    /// Distância de edição até o texto digitado.
    pub distance: usize,
    /// Igual ao digitado se ignorar acentos ("voce" → "você").
    pub same_without_accents: bool,
}

pub struct WordIndex {
    map: Map<Vec<u8>>,
    /// `sem_acento \0 original`, só para chaves que têm acento.
    folded: Set<Vec<u8>>,
}

/// Separador entre a forma sem acento e a original em `folded`.
const SEP: char = '\0';

/// Onde o índice de um pacote fica gravado: `en.sqlite` → `en.words.fst`
/// e `en.folded.fst`.
pub fn cache_path(pack: &Path) -> (PathBuf, PathBuf) {
    (
        pack.with_extension("words.fst"),
        pack.with_extension("folded.fst"),
    )
}

/// Monta o conjunto `sem_acento \0 original` das chaves com acento.
fn build_folded<'a>(keys: impl Iterator<Item = &'a str>) -> Result<Set<Vec<u8>>> {
    let mut pairs: Vec<String> = keys
        .filter_map(|k| {
            let f = fold(k);
            (f != k).then(|| format!("{f}{SEP}{k}"))
        })
        .collect();
    pairs.sort_unstable();
    pairs.dedup();
    Ok(Set::from_iter(pairs)?)
}

impl WordIndex {
    /// Lê todas as chaves do pacote e monta o índice em memória.
    pub fn build(conn: &Connection) -> Result<WordIndex> {
        // Lê sem ordenar (as tabelas já estão na ordem de inserção, então é
        // uma leitura sequencial) e ordena em Rust, bem mais rápido que o
        // GROUP BY/ORDER BY do SQLite com milhões de linhas.
        let mut keys: Vec<(String, u64)> = Vec::new();
        let mut st = conn.prepare(
            "SELECT e.word_key, e.is_form_of, count(s.id)
             FROM entries e LEFT JOIN senses s ON s.entry_id = e.id
             GROUP BY e.id",
        )?;
        let mut rows = st.query([])?;
        while let Some(row) = rows.next()? {
            let is_form_of: bool = row.get(1)?;
            let senses: i64 = row.get(2)?;
            let score = if is_form_of { 0 } else { senses.max(0) as u64 };
            keys.push((row.get(0)?, score));
        }
        let mut st = conn.prepare("SELECT DISTINCT form_key FROM forms")?;
        let mut rows = st.query([])?;
        while let Some(row) = rows.next()? {
            keys.push((row.get(0)?, 0));
        }
        keys.retain(|(k, _)| !k.is_empty());
        // Ordem de bytes UTF-8, a que o `fst` exige.
        keys.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let mut builder = MapBuilder::memory();
        let mut i = 0;
        while i < keys.len() {
            let mut score = 0;
            let mut j = i;
            while j < keys.len() && keys[j].0 == keys[i].0 {
                score += keys[j].1;
                j += 1;
            }
            builder.insert(keys[i].0.as_bytes(), score)?;
            i = j;
        }
        let map = Map::new(builder.into_inner()?)?;
        WordIndex::from_map(map)
    }

    /// Monta o índice a partir do mapa de chaves (gera o conjunto sem acentos).
    pub fn from_map(map: Map<Vec<u8>>) -> Result<WordIndex> {
        let mut keys = Vec::new();
        let mut stream = map.keys();
        while let Some(k) = stream.next() {
            if let Ok(k) = std::str::from_utf8(k)
                && !k.is_ascii()
            {
                keys.push(k.to_string());
            }
        }
        let folded = build_folded(keys.iter().map(String::as_str))?;
        Ok(WordIndex { map, folded })
    }

    /// Lê o índice gravado ao lado do pacote.
    pub fn load(pack: &Path) -> Result<WordIndex> {
        let (words, folded) = cache_path(pack);
        Ok(WordIndex {
            map: Map::new(fs::read(words)?)?,
            folded: Set::new(fs::read(folded)?)?,
        })
    }

    /// Grava o índice ao lado do pacote (em temporários que depois são
    /// renomeados, para não deixar um arquivo pela metade).
    pub fn save(&self, pack: &Path) -> Result<()> {
        let (words, folded) = cache_path(pack);
        for (path, bytes) in [
            (&words, self.map.as_fst().as_bytes()),
            (&folded, self.folded.as_fst().as_bytes()),
        ] {
            let tmp = path.with_extension("fst.tmp");
            fs::write(&tmp, bytes)?;
            fs::rename(&tmp, path)?;
        }
        Ok(())
    }

    /// Usa o índice gravado se ele for mais novo que o pacote; senão gera
    /// e tenta gravar (se a pasta não aceitar escrita, fica só em memória).
    pub fn load_or_build(pack: &Path, conn: &Connection) -> Result<WordIndex> {
        let (words, folded) = cache_path(pack);
        if is_fresh(&words, pack)
            && is_fresh(&folded, pack)
            && let Ok(index) = WordIndex::load(pack)
        {
            return Ok(index);
        }
        let index = WordIndex::build(conn)?;
        let _ = index.save(pack);
        Ok(index)
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn contains(&self, key: &str) -> bool {
        self.map.contains_key(key)
    }

    /// Nota de relevância da chave (número de acepções; 0 para flexões).
    pub fn score(&self, key: &str) -> Option<u64> {
        self.map.get(key)
    }

    /// Palavras que começam com `prefix`, as mais relevantes primeiro
    /// (mais acepções, depois as mais curtas, depois ordem alfabética).
    pub fn complete(&self, prefix: &str, limit: usize) -> Vec<String> {
        if prefix.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut stream = self
            .map
            .search(Str::new(prefix).starts_with())
            .into_stream();
        // Heap com os `limit` melhores; o topo é o pior deles.
        let mut heap: BinaryHeap<(Reverse<u64>, usize, String)> = BinaryHeap::new();
        let mut scanned = 0;
        while let Some((key, score)) = stream.next() {
            scanned += 1;
            if scanned > MAX_PREFIX_SCAN {
                break;
            }
            let Ok(word) = std::str::from_utf8(key) else {
                continue;
            };
            let item = (Reverse(score), word.chars().count(), String::new());
            if heap.len() < limit {
                heap.push((item.0, item.1, word.to_string()));
            } else if let Some(worst) = heap.peek()
                && (item.0, item.1, word) < (worst.0, worst.1, worst.2.as_str())
            {
                heap.pop();
                heap.push((item.0, item.1, word.to_string()));
            }
        }
        let mut words: Vec<String> = heap
            .into_sorted_vec()
            .into_iter()
            .map(|(_, _, w)| w)
            .collect();
        // Sem acento digitado e poucas sugestões: completa também pelas
        // palavras com acento ("aca" → "ação").
        if words.len() < limit && prefix == fold(prefix) {
            let mut extra: Vec<(Reverse<u64>, usize, String)> = Vec::new();
            let mut stream = self
                .folded
                .search(Str::new(prefix).starts_with())
                .into_stream();
            while let Some(k) = stream.next() {
                if extra.len() >= MAX_PREFIX_SCAN {
                    break;
                }
                let Some(original) = std::str::from_utf8(k)
                    .ok()
                    .and_then(|k| k.split(SEP).nth(1))
                else {
                    continue;
                };
                if words.iter().any(|w| w == original) {
                    continue;
                }
                let score = self.map.get(original).unwrap_or(0);
                extra.push((
                    Reverse(score),
                    original.chars().count(),
                    original.to_string(),
                ));
            }
            extra.sort();
            extra.dedup_by(|a, b| a.2 == b.2);
            words.extend(
                extra
                    .into_iter()
                    .map(|(_, _, w)| w)
                    .take(limit - words.len()),
            );
        }
        words
    }

    /// Chaves que ficam iguais a `word` sem acentos ("acao" → "ação").
    pub fn same_without_accents(&self, word: &str) -> Vec<String> {
        let folded = fold(word);
        let prefix = format!("{folded}{SEP}");
        let mut out = Vec::new();
        let mut stream = self
            .folded
            .search(Str::new(&prefix).starts_with())
            .into_stream();
        while let Some(k) = stream.next() {
            if let Some(original) = std::str::from_utf8(k)
                .ok()
                .and_then(|k| k.split(SEP).nth(1))
                && original != word
            {
                out.push(original.to_string());
            }
        }
        // A forma sem acento também pode ser uma palavra ("e" e "é").
        if folded != word && self.map.contains_key(&folded) {
            out.push(folded);
        }
        out
    }

    /// Palavras do índice parecidas com `word`, para "você quis dizer".
    /// Aceita 1 erro em palavras de até 5 letras e 2 nas maiores; palavras
    /// que só diferem nos acentos vêm primeiro.
    pub fn similar(&self, word: &str, limit: usize) -> Vec<Suggestion> {
        let len = word.chars().count();
        if len < 2 || limit == 0 {
            return Vec::new();
        }
        let max = if len <= 5 { 1 } else { 2 };
        let folded = fold(word);
        let mut found: Vec<(Suggestion, u64)> = Vec::new();
        for dist in (1..=max).rev() {
            // Autômatos de distância 2 sobre palavras longas podem passar do
            // limite de estados do `fst`; nesse caso tenta com distância 1.
            let Ok(aut) = Levenshtein::new(word, dist) else {
                continue;
            };
            self.collect(aut, word, &folded, &mut found);
            break;
        }
        // Palavras com vários acentos ("acao" → "ação") passam da
        // distância; o conjunto sem acentos acha essas direto.
        for original in self.same_without_accents(word) {
            let score = self.map.get(&original).unwrap_or(0);
            found.push((
                Suggestion {
                    distance: edit_distance(word, &original),
                    word: original,
                    same_without_accents: true,
                },
                score,
            ));
        }
        found.sort_by(|(a, sa), (b, sb)| {
            b.same_without_accents
                .cmp(&a.same_without_accents)
                .then(a.distance.cmp(&b.distance))
                .then(sb.cmp(sa))
                .then(a.word.cmp(&b.word))
        });
        found.dedup_by(|a, b| a.0.word == b.0.word);
        found.truncate(limit);
        found.into_iter().map(|(s, _)| s).collect()
    }

    fn collect<A: Automaton>(
        &self,
        aut: A,
        word: &str,
        folded: &str,
        out: &mut Vec<(Suggestion, u64)>,
    ) {
        let mut stream = self.map.search(aut).into_stream();
        while let Some((key, score)) = stream.next() {
            let Ok(candidate) = std::str::from_utf8(key) else {
                continue;
            };
            if candidate == word {
                continue;
            }
            out.push((
                Suggestion {
                    word: candidate.to_string(),
                    distance: edit_distance(word, candidate),
                    same_without_accents: fold(candidate) == folded,
                },
                score,
            ));
        }
    }
}

/// O índice gravado existe e é pelo menos tão novo quanto o pacote?
fn is_fresh(cache: &Path, pack: &Path) -> bool {
    let modified = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    match (modified(cache), modified(pack)) {
        (Some(c), Some(p)) => c >= p,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(words: &[(&str, u64)]) -> WordIndex {
        let mut sorted = words.to_vec();
        sorted.sort();
        let mut b = MapBuilder::memory();
        for (w, s) in sorted {
            b.insert(w, s).unwrap();
        }
        WordIndex::from_map(Map::new(b.into_inner().unwrap()).unwrap()).unwrap()
    }

    #[test]
    fn complete_prefers_words_with_more_senses() {
        let idx = index(&[
            ("go", 40),
            ("goes", 0),
            ("gone", 2),
            ("good", 30),
            ("goat", 3),
            ("went", 1),
        ]);
        assert_eq!(idx.complete("go", 3), ["go", "good", "goat"]);
        assert_eq!(idx.complete("goe", 5), ["goes"]);
        assert!(idx.complete("x", 5).is_empty());
        assert!(idx.complete("", 5).is_empty());
    }

    #[test]
    fn similar_finds_typos_and_missing_accents() {
        let idx = index(&[
            ("você", 3),
            ("voce", 0),
            ("vocês", 1),
            ("ação", 5),
            ("receive", 4),
            ("recipe", 2),
        ]);
        let s = idx.similar("voce", 5);
        assert_eq!(s[0].word, "você");
        assert!(s[0].same_without_accents);
        assert!(s.iter().all(|x| x.word != "voce"));
        assert_eq!(idx.similar("acao", 3)[0].word, "ação");
        assert_eq!(idx.similar("recieve", 3)[0].word, "receive");
        assert!(idx.similar("a", 3).is_empty());
    }

    #[test]
    fn complete_also_matches_without_accents() {
        let idx = index(&[("ação", 5), ("acabar", 2), ("você", 3)]);
        // Os achados sem acento vêm depois dos de prefixo exato.
        assert_eq!(idx.complete("aca", 5), ["acabar", "ação"]);
        assert_eq!(idx.complete("aca", 1), ["acabar"]);
        assert_eq!(idx.complete("aç", 5), ["ação"]);
        assert_eq!(idx.complete("voc", 5), ["você"]);
        assert_eq!(idx.same_without_accents("acao"), ["ação"]);
    }
}
