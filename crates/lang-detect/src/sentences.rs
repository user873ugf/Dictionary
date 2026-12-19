//! Divisão do texto em frases, com posições em unidades UTF-16 (como as
//! strings do JavaScript e o LanguageTool contam).

/// Uma frase do texto, sem os espaços das pontas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sentence {
    /// Início, em unidades UTF-16.
    pub offset: usize,
    /// Tamanho, em unidades UTF-16.
    pub length: usize,
    pub text: String,
}

/// Sinais que terminam uma frase.
fn is_terminal(ch: char) -> bool {
    matches!(ch, '.' | '!' | '?' | '…' | '。' | '！' | '？')
}

/// Sinais que podem vir logo depois do fim da frase e ainda fazem parte
/// dela ("Ele disse: 'Vem!'" ou "(ok.)").
fn is_closing(ch: char) -> bool {
    is_terminal(ch) || matches!(ch, '"' | '\'' | '”' | '’' | ')' | ']' | '»')
}

/// Divide o texto em frases: depois de `.`, `!`, `?` ou `…` seguidos de
/// espaço e de algo que não comece com letra minúscula ("Sr. silva", "e.g.
/// the" não quebram), e em cada quebra de linha.
pub fn sentences(text: &str) -> Vec<Sentence> {
    let chars: Vec<(usize, usize, char)> = {
        // (posição UTF-16, posição em bytes, caractere)
        let mut pos = 0;
        text.char_indices()
            .map(|(byte, ch)| {
                let item = (pos, byte, ch);
                pos += ch.len_utf16();
                item
            })
            .collect()
    };
    let total16: usize = text.encode_utf16().count();
    let mut out = Vec::new();
    // Índice (em `chars`) do primeiro caractere da frase atual.
    let mut start: Option<usize> = None;
    let mut i = 0;
    let push = |out: &mut Vec<Sentence>, from: usize, to: usize| {
        // `to` é exclusivo; tira os espaços do fim.
        let mut to = to;
        while to > from && chars[to - 1].2.is_whitespace() {
            to -= 1;
        }
        if to <= from {
            return;
        }
        let (off16, byte_from, _) = chars[from];
        let (end16, byte_to) = if to < chars.len() {
            (chars[to].0, chars[to].1)
        } else {
            (total16, text.len())
        };
        out.push(Sentence {
            offset: off16,
            length: end16 - off16,
            text: text[byte_from..byte_to].to_string(),
        });
    };
    while i < chars.len() {
        let ch = chars[i].2;
        if start.is_none() {
            if !ch.is_whitespace() {
                start = Some(i);
            } else {
                i += 1;
                continue;
            }
        }
        if ch == '\n' || ch == '\r' || ch == '\u{2029}' {
            if let Some(s) = start.take() {
                push(&mut out, s, i);
            }
            i += 1;
            continue;
        }
        if is_terminal(ch) {
            let mut end = i + 1;
            while end < chars.len() && is_closing(chars[end].2) {
                end += 1;
            }
            let at_end = end >= chars.len();
            let followed_by_space = !at_end && chars[end].2.is_whitespace();
            if at_end {
                break;
            }
            if followed_by_space {
                // Primeiro caractere depois dos espaços (na mesma linha).
                let mut next = end;
                while next < chars.len() && chars[next].2.is_whitespace() && chars[next].2 != '\n' {
                    next += 1;
                }
                let lower = next < chars.len() && chars[next].2.is_lowercase();
                if !lower && let Some(s) = start.take() {
                    push(&mut out, s, end);
                }
            }
            i = end;
            continue;
        }
        i += 1;
    }
    if let Some(s) = start {
        push(&mut out, s, chars.len());
    }
    out
}

/// Número de palavras com letras ("e-mail" e "don't" contam uma vez;
/// números e emojis não contam).
pub fn word_count(text: &str) -> usize {
    let mut count = 0;
    let mut in_word = false;
    let mut prev_joiner = false;
    for ch in text.chars() {
        if ch.is_alphabetic() {
            if !in_word {
                count += 1;
                in_word = true;
            }
            prev_joiner = false;
        } else if in_word && !prev_joiner && matches!(ch, '\'' | '’' | '-') {
            prev_joiner = true;
        } else {
            in_word = false;
            prev_joiner = false;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(text: &str) -> Vec<String> {
        sentences(text).into_iter().map(|s| s.text).collect()
    }

    #[test]
    fn splits_on_terminal_punctuation_and_newlines() {
        assert_eq!(
            texts("Oi, tudo bem? I'm fine, thanks!  Vamos lá...\nNova linha"),
            [
                "Oi, tudo bem?",
                "I'm fine, thanks!",
                "Vamos lá...",
                "Nova linha"
            ]
        );
    }

    #[test]
    fn keeps_abbreviations_and_numbers() {
        assert_eq!(
            texts("Falei com o Sr. silva sobre 3.5 kg. Use e.g. the docs."),
            ["Falei com o Sr. silva sobre 3.5 kg.", "Use e.g. the docs."]
        );
    }

    #[test]
    fn closing_quotes_stay_with_the_sentence() {
        assert_eq!(
            texts("Ele disse: “Vem!” Depois saiu."),
            ["Ele disse: “Vem!”", "Depois saiu."]
        );
    }

    #[test]
    fn offsets_are_utf16() {
        let s = sentences("😀 Olá. Tudo bem?");
        assert_eq!(s[0].offset, 0);
        assert_eq!(s[0].length, 7); // emoji (2) + " Olá."
        assert_eq!(s[1].offset, 8);
        assert_eq!(s[1].text, "Tudo bem?");
        let total: usize = "😀 Olá. Tudo bem?".encode_utf16().count();
        assert_eq!(s[1].offset + s[1].length, total);
    }

    #[test]
    fn empty_and_blank_texts() {
        assert!(sentences("").is_empty());
        assert!(sentences("  \n\t ").is_empty());
        assert_eq!(texts("  oi  "), ["oi"]);
    }

    #[test]
    fn counts_words_with_letters() {
        assert_eq!(word_count("Don't stop, e-mail me 2 times 😀"), 5);
        assert_eq!(word_count("123 456 !!"), 0);
        assert_eq!(word_count("Olá"), 1);
        assert_eq!(word_count("a - b"), 2);
    }
}
