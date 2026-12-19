//! Comparação sem acentos ("voce" ≈ "você").

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Tira acentos e passa para minúsculas: "Você" → "voce", "ação" → "acao".
pub fn fold(text: &str) -> String {
    text.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Distância de edição (Levenshtein) entre duas palavras, contada em
/// caracteres, não em bytes.
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fold_removes_accents_and_case() {
        assert_eq!(fold("Você"), "voce");
        assert_eq!(fold("AÇÃO"), "acao");
        assert_eq!(fold("pão-de-ló"), "pao-de-lo");
        assert_eq!(fold("went"), "went");
    }

    #[test]
    fn edit_distance_counts_chars() {
        assert_eq!(edit_distance("went", "went"), 0);
        assert_eq!(edit_distance("recieve", "receive"), 2);
        assert_eq!(edit_distance("voce", "você"), 1);
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("fizeram", "fizera"), 1);
    }
}
