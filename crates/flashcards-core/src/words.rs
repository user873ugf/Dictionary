//! O verso das palavras: tradução no dicionário bilíngue (inglês) ou
//! definição no monolíngue (português, ou inglês sem tradução).

use dict_core::{Bilingual, BilingualResult, Library, LookupResult};

/// O que o dicionário diz de uma palavra, já pronto para o cartão.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WordDetails {
    /// Lema, quando a palavra é uma flexão ("went" → "go").
    pub lemma: Option<String>,
    /// Classe gramatical do primeiro verbete (`verb`, `noun`...).
    pub pos: Option<String>,
    /// "pt" ou "en".
    pub lang: Option<String>,
    /// Uma linha por classe ou acepção.
    pub meaning: Vec<String>,
    /// Frase de exemplo, com a tradução se houver.
    pub example: Option<String>,
}

/// De onde vem o verso das palavras. O app usa [`DictWords`]; os testes e
/// quem não tem os pacotes abertos podem usar [`NoWords`] ou outra.
pub trait WordSource {
    /// `lang` é o idioma guardado no histórico, se houver ("pt", "en-US"...).
    fn word(&self, text: &str, lang: Option<&str>) -> Option<WordDetails>;
}

/// Sem dicionário: só entram os cartões que o histórico completa sozinho.
pub struct NoWords;

impl WordSource for NoWords {
    fn word(&self, _: &str, _: Option<&str>) -> Option<WordDetails> {
        None
    }
}

/// Os pacotes abertos pelo app.
pub struct DictWords<'a> {
    pub library: &'a Library,
    pub bilingual: &'a [Bilingual],
}

/// Traduções por classe mostradas no verso.
const MAX_CLASSES: usize = 3;
/// Traduções por classe.
const MAX_TRANSLATIONS: usize = 4;
/// Acepções de uma definição.
const MAX_SENSES: usize = 3;

impl WordSource for DictWords<'_> {
    fn word(&self, text: &str, lang: Option<&str>) -> Option<WordDetails> {
        let pt_first = lang.is_some_and(|l| l.to_lowercase().starts_with("pt"));
        let bilingual = || {
            self.bilingual
                .iter()
                .filter_map(|b| b.lookup(text).ok())
                .find_map(|r| from_bilingual(&r))
        };
        let monolingual = || {
            let results = self.library.lookup(text).ok()?;
            let ordered: Vec<&LookupResult> = if pt_first {
                results
                    .iter()
                    .filter(|r| r.language.code() == "pt")
                    .chain(results.iter().filter(|r| r.language.code() != "pt"))
                    .collect()
            } else {
                results.iter().collect()
            };
            ordered.into_iter().find_map(from_lookup)
        };
        if pt_first {
            monolingual().or_else(bilingual)
        } else {
            bilingual().or_else(monolingual)
        }
    }
}

/// "anything" → "pronome: nada, qualquer coisa, algo".
pub fn from_bilingual(r: &BilingualResult) -> Option<WordDetails> {
    let first = r.entries.first()?;
    let query = r.query.to_lowercase();
    let mut meaning = Vec::new();
    let mut example = None;
    for e in r.entries.iter().take(MAX_CLASSES) {
        let words: Vec<&str> = e
            .translations
            .iter()
            .take(MAX_TRANSLATIONS)
            .map(|t| t.word.as_str())
            .collect();
        if words.is_empty() {
            continue;
        }
        meaning.push(format!("{}: {}", pos_label(&e.pos), words.join(", ")));
        if example.is_none() {
            example = e
                .translations
                .iter()
                .flat_map(|t| &t.examples)
                .next()
                .map(|x| match &x.translation {
                    Some(tr) => format!("{} — {}", x.text, tr),
                    None => x.text.clone(),
                });
        }
    }
    if meaning.is_empty() {
        return None;
    }
    Some(WordDetails {
        lemma: (first.word.to_lowercase() != query).then(|| first.word.clone()),
        pos: Some(first.pos.clone()),
        lang: Some(r.source.code().to_string()),
        meaning,
        example,
    })
}

/// "fizeram" → "(fazer) 1. realizar...; 2. ...".
pub fn from_lookup(r: &LookupResult) -> Option<WordDetails> {
    let entry = r.entries.iter().find(|e| !e.is_form_of)?;
    let senses: Vec<_> = entry
        .senses
        .iter()
        .filter(|s| !s.gloss.trim().is_empty())
        .take(MAX_SENSES)
        .collect();
    if senses.is_empty() {
        return None;
    }
    let numbered = senses.len() > 1;
    let meaning = senses
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if numbered {
                format!("{}. {}", i + 1, s.gloss.trim())
            } else {
                s.gloss.trim().to_string()
            }
        })
        .collect();
    let example = senses
        .iter()
        .flat_map(|s| &s.examples)
        .next()
        .map(|x| match &x.translation {
            Some(tr) => format!("{} — {}", x.text, tr),
            None => x.text.clone(),
        });
    let query = r.corrected.as_deref().unwrap_or(&r.query).to_lowercase();
    Some(WordDetails {
        lemma: (entry.word.to_lowercase() != query).then(|| entry.word.clone()),
        pos: Some(entry.pos.clone()),
        lang: Some(r.language.code().to_string()),
        meaning,
        example,
    })
}

/// Classe gramatical em português, como o `posLabel` de `src/lib/format.ts`.
pub fn pos_label(pos: &str) -> &str {
    match pos {
        "noun" => "substantivo",
        "verb" => "verbo",
        "adj" => "adjetivo",
        "adv" => "advérbio",
        "pron" => "pronome",
        "prep" => "preposição",
        "conj" => "conjunção",
        "intj" => "interjeição",
        "det" => "determinante",
        "article" => "artigo",
        "num" => "numeral",
        "particle" => "partícula",
        "phrase" => "expressão",
        "prep_phrase" => "locução prepositiva",
        "proverb" => "provérbio",
        "prefix" => "prefixo",
        "suffix" => "sufixo",
        "contraction" => "contração",
        "abbrev" => "abreviação",
        other => other,
    }
}
