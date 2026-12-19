//! Divide um texto em frases para traduzir uma por uma.
//!
//! Os modelos OPUS-MT foram treinados com frases soltas: um parágrafo
//! inteiro de uma vez sai pior (e mais lento) do que frase por frase em
//! lote. As quebras de linha e os espaços entre as frases são guardados
//! para remontar o texto traduzido com o mesmo formato.

/// Um pedaço do texto: uma frase para traduzir ou o espaço entre frases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece<'a> {
    Sentence(&'a str),
    Gap(&'a str),
}

/// Abreviações que terminam em ponto sem acabar a frase.
const ABBREVIATIONS: &[&str] = &[
    "mr", "mrs", "ms", "dr", "prof", "sr", "sra", "srta", "jr", "st", "vs", "etc", "e.g", "i.e",
    "no", "nº", "p", "pp", "fig", "ex", "av", "cap", "vol", "dra",
];

/// Divide em frases (pelo `.`, `!`, `?`, `…` seguidos de espaço e de
/// maiúscula, número ou aspas) e em linhas.
pub fn split(text: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let mut start = 0; // começo do pedaço atual
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut i = 0;

    // Primeiro separa as linhas; depois, as frases dentro de cada linha.
    while i < chars.len() {
        let (pos, c) = chars[i];
        if c == '\n' || c == '\r' {
            push_line(&mut pieces, &text[start..pos]);
            let gap_start = pos;
            while i < chars.len() && chars[i].1.is_whitespace() {
                i += 1;
            }
            let gap_end = chars.get(i).map_or(text.len(), |&(p, _)| p);
            pieces.push(Piece::Gap(&text[gap_start..gap_end]));
            start = gap_end;
            continue;
        }
        i += 1;
    }
    push_line(&mut pieces, &text[start..]);
    pieces
}

/// Divide uma linha (sem `\n`) em frases e espaços.
fn push_line<'a>(pieces: &mut Vec<Piece<'a>>, line: &'a str) {
    if line.is_empty() {
        return;
    }
    // Espaço no começo da linha.
    let trimmed_start = line.len() - line.trim_start().len();
    if trimmed_start > 0 {
        pieces.push(Piece::Gap(&line[..trimmed_start]));
    }
    let body = &line[trimmed_start..];
    let mut start = 0;
    let idx: Vec<(usize, char)> = body.char_indices().collect();
    let mut i = 0;
    while i < idx.len() {
        let (pos, c) = idx[i];
        if matches!(c, '.' | '!' | '?' | '…') {
            // Junta "?!", "..." e aspas/parênteses que fecham a frase.
            let mut j = i + 1;
            while j < idx.len()
                && matches!(
                    idx[j].1,
                    '.' | '!' | '?' | '…' | '"' | '”' | '’' | ')' | '»'
                )
            {
                j += 1;
            }
            let end = idx.get(j).map_or(body.len(), |&(p, _)| p);
            // Precisa de espaço depois e de um começo de frase.
            let mut k = j;
            while k < idx.len() && idx[k].1.is_whitespace() {
                k += 1;
            }
            let next = idx.get(k).map(|&(_, c)| c);
            let starts_sentence = next.is_some_and(|n| {
                n.is_uppercase()
                    || n.is_numeric()
                    || matches!(n, '"' | '“' | '«' | '(' | '¿' | '¡' | '-' | '—')
            });
            if k > j && starts_sentence && !(c == '.' && is_abbreviation(&body[start..pos])) {
                pieces.push(Piece::Sentence(&body[start..end]));
                let next_start = idx[k].0;
                pieces.push(Piece::Gap(&body[end..next_start]));
                start = next_start;
                i = k;
                continue;
            }
            i = j;
            continue;
        }
        i += 1;
    }
    let rest = &body[start..];
    let trimmed = rest.trim_end();
    if !trimmed.is_empty() {
        pieces.push(Piece::Sentence(trimmed));
    }
    if trimmed.len() < rest.len() {
        pieces.push(Piece::Gap(&rest[trimmed.len()..]));
    }
}

/// A última palavra antes do ponto é uma abreviação ("Dr.") ou uma
/// inicial ("J.")?
fn is_abbreviation(before: &str) -> bool {
    let word = before
        .rsplit(|c: char| c.is_whitespace() || c == '(')
        .next()
        .unwrap_or("");
    let lower = word.to_lowercase();
    ABBREVIATIONS.contains(&lower.as_str())
        || (word.chars().count() == 1 && word.chars().all(char::is_uppercase))
}

/// Remonta o texto, trocando cada frase pela tradução correspondente.
pub fn join(pieces: &[Piece<'_>], translations: &[String]) -> String {
    let mut out = String::new();
    let mut next = translations.iter();
    for piece in pieces {
        match piece {
            Piece::Sentence(_) => out.push_str(next.next().map_or("", String::as_str)),
            Piece::Gap(g) => out.push_str(g),
        }
    }
    out
}

/// Só as frases, na ordem.
pub fn sentences<'a>(pieces: &[Piece<'a>]) -> Vec<&'a str> {
    pieces
        .iter()
        .filter_map(|p| match p {
            Piece::Sentence(s) => Some(*s),
            Piece::Gap(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sents(text: &str) -> Vec<&str> {
        sentences(&split(text))
    }

    #[test]
    fn splits_sentences() {
        assert_eq!(
            sents("I went home. It was late! Were you there?"),
            ["I went home.", "It was late!", "Were you there?"]
        );
        assert_eq!(sents("Uma frase só"), ["Uma frase só"]);
        assert_eq!(sents("  "), Vec::<&str>::new());
    }

    #[test]
    fn keeps_abbreviations_and_decimals() {
        assert_eq!(
            sents("Dr. Smith paid 3.5 dollars. Then he left."),
            ["Dr. Smith paid 3.5 dollars.", "Then he left."]
        );
        assert_eq!(
            sents("J. K. Rowling wrote it."),
            ["J. K. Rowling wrote it."]
        );
        assert_eq!(sents("Wait... what?"), ["Wait... what?"]);
    }

    #[test]
    fn closing_quotes_stay_with_sentence() {
        assert_eq!(
            sents("He said “stop.” Then nothing."),
            ["He said “stop.”", "Then nothing."]
        );
    }

    #[test]
    fn keeps_lines_and_spacing() {
        let text = "First line. Second.\n\n  Third line\n";
        let pieces = split(text);
        assert_eq!(sents(text), ["First line.", "Second.", "Third line"]);
        let out = join(
            &pieces,
            &["A.".to_string(), "B.".to_string(), "C".to_string()],
        );
        assert_eq!(out, "A. B.\n\n  C\n");
    }

    #[test]
    fn join_roundtrip() {
        let text = "One. Two?  Three!\r\nFour";
        let pieces = split(text);
        let same: Vec<String> = sentences(&pieces).iter().map(|s| s.to_string()).collect();
        assert_eq!(join(&pieces, &same), text);
    }
}
