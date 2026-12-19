//! Corpora paralelos inglês–português: Tatoeba e OPUS.
//!
//! Servem para duas coisas no `en-pt.sqlite`: ordenar as traduções pela
//! frequência com que aparecem junto da palavra inglesa e dar as frases de
//! exemplo bilíngues.
//!
//! - **Tatoeba**: frases curtas e revisadas. Os arquivos por idioma
//!   (`eng_sentences.tsv.bz2`, `por_sentences.tsv.bz2`) e os vínculos
//!   português → inglês (`por-eng_links.tsv.bz2`). Licença CC BY 2.0 FR.
//! - **OPUS**: o corpus OpenSubtitles en-pt no formato Moses (um zip com
//!   dois arquivos de texto alinhados linha a linha). Muitos milhões de
//!   pares de frases do dia a dia, bom para a frequência.

use crate::sources::{Downloaded, fetch};
use anyhow::{Context, Result, bail};
use bzip2::read::MultiBzDecoder;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

/// Um arquivo de um corpus para baixar.
#[derive(Debug, Clone, Copy)]
pub struct CorpusFile {
    pub url: &'static str,
    /// Nome em `<dados>/downloads`.
    pub file_name: &'static str,
}

pub const TATOEBA_ENG: CorpusFile = CorpusFile {
    url: "https://downloads.tatoeba.org/exports/per_language/eng/eng_sentences.tsv.bz2",
    file_name: "tatoeba-eng_sentences.tsv.bz2",
};
pub const TATOEBA_POR: CorpusFile = CorpusFile {
    url: "https://downloads.tatoeba.org/exports/per_language/por/por_sentences.tsv.bz2",
    file_name: "tatoeba-por_sentences.tsv.bz2",
};
pub const TATOEBA_LINKS: CorpusFile = CorpusFile {
    url: "https://downloads.tatoeba.org/exports/per_language/por/por-eng_links.tsv.bz2",
    file_name: "tatoeba-por-eng_links.tsv.bz2",
};
pub const OPUS_OPENSUBTITLES: CorpusFile = CorpusFile {
    url: "https://object.pouta.csc.fi/OPUS-OpenSubtitles/v2018/moses/en-pt.txt.zip",
    file_name: "opus-OpenSubtitles-en-pt.txt.zip",
};

/// Arquivos já baixados do Tatoeba.
#[derive(Debug, Clone)]
pub struct TatoebaFiles {
    pub eng: PathBuf,
    pub por: PathBuf,
    pub links: PathBuf,
}

pub fn download_tatoeba(downloads: &Path, force: bool) -> Result<(TatoebaFiles, Vec<Downloaded>)> {
    let eng = fetch(downloads, TATOEBA_ENG.file_name, TATOEBA_ENG.url, force)?;
    let por = fetch(downloads, TATOEBA_POR.file_name, TATOEBA_POR.url, force)?;
    let links = fetch(downloads, TATOEBA_LINKS.file_name, TATOEBA_LINKS.url, force)?;
    Ok((
        TatoebaFiles {
            eng: eng.path.clone(),
            por: por.path.clone(),
            links: links.path.clone(),
        },
        vec![eng, por, links],
    ))
}

pub fn download_opus(downloads: &Path, force: bool) -> Result<Downloaded> {
    fetch(
        downloads,
        OPUS_OPENSUBTITLES.file_name,
        OPUS_OPENSUBTITLES.url,
        force,
    )
}

/// Um par de frases alinhadas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
    pub en: String,
    pub pt: String,
}

/// Abre um arquivo de texto, comprimido com bzip2 ou não (decide pelos
/// primeiros bytes, `BZh`).
pub fn open_text(path: &Path) -> Result<Box<dyn BufRead>> {
    let mut f =
        File::open(path).with_context(|| format!("não consegui abrir {}", path.display()))?;
    let mut magic = [0u8; 3];
    let n = f.read(&mut magic)?;
    drop(f);
    let f = File::open(path)?;
    const BUF: usize = 1 << 20;
    if n == 3 && &magic == b"BZh" {
        Ok(Box::new(BufReader::with_capacity(
            BUF,
            MultiBzDecoder::new(BufReader::with_capacity(BUF, f)),
        )))
    } else {
        Ok(Box::new(BufReader::with_capacity(BUF, f)))
    }
}

/// Lê `id<TAB>idioma<TAB>texto` e guarda os textos dos ids em `wanted`
/// (ou todos, se `wanted` for `None`).
fn read_sentences(path: &Path, wanted: Option<&HashSet<u64>>) -> Result<HashMap<u64, String>> {
    let mut out = HashMap::new();
    for line in open_text(path)?.lines() {
        let line = line.with_context(|| format!("erro lendo {}", path.display()))?;
        let mut parts = line.splitn(3, '\t');
        let (Some(id), Some(_lang), Some(text)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let Ok(id) = id.trim().parse::<u64>() else {
            continue;
        };
        if wanted.is_some_and(|w| !w.contains(&id)) {
            continue;
        }
        let text = text.trim();
        if !text.is_empty() {
            out.insert(id, text.to_string());
        }
    }
    Ok(out)
}

/// Todos os pares inglês–português do Tatoeba. Uma frase portuguesa com
/// várias traduções inglesas gera um par para cada.
pub fn tatoeba_pairs(files: &TatoebaFiles) -> Result<Vec<Pair>> {
    let mut links = Vec::new();
    for line in open_text(&files.links)?.lines() {
        let line = line.with_context(|| format!("erro lendo {}", files.links.display()))?;
        let mut parts = line.split('\t');
        let (Some(a), Some(b)) = (parts.next(), parts.next()) else {
            continue;
        };
        if let (Ok(por), Ok(eng)) = (a.trim().parse::<u64>(), b.trim().parse::<u64>()) {
            links.push((por, eng));
        }
    }
    let por = read_sentences(&files.por, None)?;
    let eng_ids: HashSet<u64> = links.iter().map(|&(_, e)| e).collect();
    let eng = read_sentences(&files.eng, Some(&eng_ids))?;
    let mut pairs: Vec<Pair> = links
        .iter()
        .filter_map(|(p, e)| {
            Some(Pair {
                en: eng.get(e)?.clone(),
                pt: por.get(p)?.clone(),
            })
        })
        .collect();
    // Ordem estável (por id do Tatoeba) e sem pares repetidos.
    let mut seen = HashSet::new();
    pairs.retain(|p| seen.insert((p.en.clone(), p.pt.clone())));
    Ok(pairs)
}

/// Lê os pares de um zip do OPUS no formato Moses: dois arquivos alinhados
/// linha a linha, terminados em `.en` e `.pt`. Chama `f` para cada par.
pub fn for_each_moses_pair(zip_path: &Path, mut f: impl FnMut(&str, &str)) -> Result<u64> {
    let open = || -> Result<zip::ZipArchive<BufReader<File>>> {
        let file = File::open(zip_path)
            .with_context(|| format!("não consegui abrir {}", zip_path.display()))?;
        zip::ZipArchive::new(BufReader::new(file))
            .with_context(|| format!("{} não é um zip válido", zip_path.display()))
    };
    let mut a = open()?;
    let names: Vec<String> = a
        .file_names()
        .map(|n| n.map(|n| n.into_owned()))
        .collect::<Result<_, _>>()?;
    let find = |suffix: &str| {
        names
            .iter()
            .find(|n| n.ends_with(suffix))
            .cloned()
            .with_context(|| format!("{} não tem um arquivo *{suffix}", zip_path.display()))
    };
    let (en_name, pt_name) = (find(".en")?, find(".pt")?);
    // Dois leitores ao mesmo tempo precisam de dois `ZipArchive`.
    let mut b = open()?;
    let en = BufReader::with_capacity(1 << 20, a.by_name(&en_name)?);
    let pt = BufReader::with_capacity(1 << 20, b.by_name(&pt_name)?);
    let mut n = 0u64;
    let mut pt_lines = pt.lines();
    for en_line in en.lines() {
        let en_line = en_line.context("erro lendo o lado inglês do OPUS")?;
        let Some(pt_line) = pt_lines.next() else {
            bail!("os arquivos do OPUS não têm o mesmo número de linhas");
        };
        let pt_line = pt_line.context("erro lendo o lado português do OPUS")?;
        n += 1;
        f(en_line.trim(), pt_line.trim());
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corpus_files_have_distinct_names() {
        let names = [
            TATOEBA_ENG.file_name,
            TATOEBA_POR.file_name,
            TATOEBA_LINKS.file_name,
            OPUS_OPENSUBTITLES.file_name,
        ];
        let set: HashSet<_> = names.iter().collect();
        assert_eq!(set.len(), names.len());
    }
}
