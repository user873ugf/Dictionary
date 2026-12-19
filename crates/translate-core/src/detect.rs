//! Detecção do idioma de origem (só português ou inglês), para decidir o
//! sentido da tradução sem perguntar ao usuário.
//!
//! Conta palavras muito frequentes de cada idioma e letras que só o
//! português usa (ã, ç, õ, ê...). É simples, mas para escolher entre dois
//! idiomas tão diferentes acerta quase sempre já numa frase curta.

use dict_core::Language;

/// Palavras curtas e frequentes que quase só aparecem em inglês.
const EN_WORDS: &[&str] = &[
    "the", "and", "is", "are", "was", "were", "be", "been", "of", "to", "in", "on", "at", "for",
    "with", "it", "this", "that", "these", "those", "i", "you", "he", "she", "we", "they", "my",
    "your", "his", "her", "our", "their", "have", "has", "had", "do", "does", "did", "not", "what",
    "which", "who", "when", "where", "why", "how", "will", "would", "can", "could", "should",
    "from", "by", "an", "or", "but", "if", "there", "here", "about", "all", "just", "so", "than",
    "then", "them", "him", "me", "us", "it's", "don't", "i'm", "can't", "won't", "very", "more",
    "some", "any", "out", "up", "into", "get", "got", "like", "know", "think",
];

/// Palavras curtas e frequentes que quase só aparecem em português.
const PT_WORDS: &[&str] = &[
    "o", "os", "um", "uma", "uns", "umas", "de", "do", "da", "dos", "das", "em", "na", "nos",
    "nas", "que", "não", "é", "e", "com", "para", "por", "pelo", "pela", "se", "mas", "eu", "ele",
    "ela", "eles", "elas", "você", "vocês", "nós", "meu", "minha", "seu", "sua", "isso", "isto",
    "este", "esta", "esse", "essa", "aquele", "aquela", "foi", "era", "são", "está", "estão",
    "tem", "têm", "muito", "mais", "também", "já", "quando", "onde", "como", "porque", "então",
    "ao", "aos", "à", "às", "lhe", "me", "te", "nem", "sem", "sobre", "fazer", "ser", "estar",
    "ter", "vai", "vou", "aqui", "ali", "hoje", "ainda", "tudo",
];

/// Letras que o inglês não usa (fora de empréstimos raros).
const PT_LETTERS: &[char] = &[
    'ã', 'õ', 'ç', 'á', 'é', 'í', 'ó', 'ú', 'â', 'ê', 'ô', 'à', 'Ã', 'Õ', 'Ç', 'Á', 'É', 'Í', 'Ó',
    'Ú', 'Â', 'Ê', 'Ô', 'À',
];

/// Pontuação de cada idioma (positivo = português).
pub fn score(text: &str) -> i32 {
    let mut score = 0;
    for word in text
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’'))
        .filter(|w| !w.is_empty())
    {
        let lower = word.to_lowercase().replace('’', "'");
        let en = EN_WORDS.contains(&lower.as_str());
        let pt = PT_WORDS.contains(&lower.as_str());
        match (en, pt) {
            (true, false) => score -= 2,
            (false, true) => score += 2,
            _ => {}
        }
        if lower.chars().any(|c| PT_LETTERS.contains(&c)) {
            score += 3;
        }
        // Terminações típicas: "-ção", "-mente", "-ing", "-tion".
        if lower.ends_with("ção") || lower.ends_with("ções") || lower.ends_with("mente") {
            score += 1;
        }
        if lower.len() > 4 && (lower.ends_with("ing") || lower.ends_with("tion")) {
            score -= 1;
        }
    }
    score
}

/// Idioma provável do texto, ou `None` se não der para saber (ex.: "OK").
pub fn detect(text: &str) -> Option<Language> {
    match score(text) {
        s if s > 0 => Some(Language::Pt),
        s if s < 0 => Some(Language::En),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_english() {
        for s in [
            "I went home after the party.",
            "This is a short sentence to translate.",
            "Where did you put my keys?",
            "Running quickly through the station",
        ] {
            assert_eq!(detect(s), Some(Language::En), "{s}");
        }
    }

    #[test]
    fn detects_portuguese() {
        for s in [
            "Eles fizeram tudo o que podiam.",
            "Não sei onde deixei as chaves.",
            "A tradução precisa ser rápida",
            "Você vem amanhã?",
        ] {
            assert_eq!(detect(s), Some(Language::Pt), "{s}");
        }
    }

    #[test]
    fn unknown_when_no_clues() {
        assert_eq!(detect("OK"), None);
        assert_eq!(detect("12345"), None);
        assert_eq!(detect(""), None);
    }
}
