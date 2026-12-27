//! Análise morfológica e sintática offline, para a aba Raio-X.
//!
//! - [`words`] divide a frase em palavras;
//! - [`net`] roda o modelo (um por idioma, [`manifest`]) sobre elas;
//! - [`school`] traduz o resultado para a gramática brasileira;
//! - [`verbs`] confere os verbos com o dicionário;
//! - [`install`] baixa os modelos e [`pack`] é o arquivo deles no disco.

pub mod install;
mod lexicon;
pub mod manifest;
pub mod net;
pub mod pack;
pub mod school;
mod tree;
pub mod verbs;
pub mod words;

use net::{Network, Parsed};
use words::Word;

pub use lang_detect::Lang;

/// Uma frase analisada: as palavras e o que o modelo disse de cada uma.
pub struct Analysis {
    pub words: Vec<Word>,
    pub parsed: Vec<Parsed>,
}

/// Quanto o modelo confia nas palavras do trecho, para comparar duas
/// divisões dele: vale a parte em que ele confia menos.
fn score(analysis: &Analysis, piece: &[Word]) -> f32 {
    let (Some(first), Some(last)) = (piece.first(), piece.last()) else {
        return 0.0;
    };
    analysis
        .words
        .iter()
        .zip(&analysis.parsed)
        .filter(|(w, _)| w.start >= first.start && w.end <= last.end)
        .map(|(_, p)| {
            // Artigo de um verbo ("os basta") é sinal de divisão errada.
            let governor = p.head.map(|h| analysis.parsed[h].upos.as_str());
            if p.deprel == "det" && matches!(governor, Some("VERB" | "AUX")) {
                0.0
            } else {
                p.upos_confidence * p.deprel_confidence
            }
        })
        .fold(1.0, f32::min)
}

fn parse(net: &Network, words: Vec<Word>) -> Result<Analysis, String> {
    let forms: Vec<&str> = words.iter().map(|w| w.form.as_str()).collect();
    let mut parsed = Vec::with_capacity(forms.len());
    // Frases maiores que o modelo aceita vão em pedaços.
    let mut from = 0;
    while from < forms.len() {
        let mut to = forms.len();
        while to - from > 1 && !net.fits(&forms[from..to])? {
            to = from + (to - from) / 2;
        }
        for mut p in net.parse(&forms[from..to])? {
            p.head = p.head.map(|h| h + from);
            parsed.push(p);
        }
        from = to;
    }
    Ok(Analysis { words, parsed })
}

/// Analisa uma frase.
pub fn analyze(net: &Network, sentence: &str, lang: Lang) -> Result<Analysis, String> {
    let pieces = words::split(sentence, lang);
    let mut chosen = vec![0; pieces.len()];
    let build = |chosen: &[usize]| -> Vec<Word> {
        pieces
            .iter()
            .zip(chosen)
            .flat_map(|(options, i)| options[*i].clone())
            .collect()
    };
    let mut best = parse(net, build(&chosen))?;
    for (i, options) in pieces.iter().enumerate() {
        for (option, piece) in options.iter().enumerate().skip(1) {
            let before = std::mem::replace(&mut chosen[i], option);
            let other = parse(net, build(&chosen))?;
            // Empate fica com o verbo em "consigo", bem mais comum que "com si".
            let margin = if piece[0].form.eq_ignore_ascii_case("consigo") {
                0.02
            } else {
                0.0
            };
            if score(&other, piece) + margin > score(&best, piece) {
                best = other;
            } else {
                chosen[i] = before;
            }
        }
    }
    Ok(best)
}
