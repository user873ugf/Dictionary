/// O que fazer com o texto que o usuário selecionou ou digitou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryKind {
    /// Texto vazio depois de normalizar.
    Empty,
    /// Palavra ou expressão curta: abrir o verbete no dicionário.
    Lookup,
    /// Frase ou texto: mandar para o tradutor.
    Sentence,
}

/// Expressões com até este número de palavras vão para o dicionário
/// ("look up", "by and large"); acima disso, para o tradutor.
pub const MAX_LOOKUP_WORDS: usize = 3;

/// Normaliza o texto antes da busca: remove espaços extras, quebras de linha
/// e pontuação nas pontas, mas preserva maiúsculas e acentos (a busca
/// decide depois se ignora caixa).
pub fn normalize(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_string()
}

/// Decide entre consultar no dicionário ou traduzir.
pub fn classify(text: &str) -> QueryKind {
    let normalized = normalize(text);
    if normalized.is_empty() {
        return QueryKind::Empty;
    }
    let words = normalized.split(' ').count();
    // Uma palavra solta com ponto ("went.") continua sendo consulta;
    // várias palavras com pontuação de frase ("I went home.") são frase.
    let has_sentence_punct = text.contains(['.', '!', '?', ';', ':']);
    if words == 1 || (words <= MAX_LOOKUP_WORDS && !has_sentence_punct) {
        QueryKind::Lookup
    } else {
        QueryKind::Sentence
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_trims_whitespace_and_edge_punctuation() {
        assert_eq!(normalize("  anything,\n"), "anything");
        assert_eq!(normalize("“fizeram”."), "fizeram");
        assert_eq!(normalize("look \t  up"), "look up");
        assert_eq!(normalize("¿Qué?"), "Qué");
        assert_eq!(normalize("   "), "");
    }

    #[test]
    fn normalize_keeps_inner_hyphens_and_apostrophes() {
        assert_eq!(normalize("guarda-chuva"), "guarda-chuva");
        assert_eq!(normalize("don't!"), "don't");
    }

    #[test]
    fn classify_words_and_sentences() {
        assert_eq!(classify(""), QueryKind::Empty);
        assert_eq!(classify("went"), QueryKind::Lookup);
        assert_eq!(classify("went."), QueryKind::Lookup);
        assert_eq!(classify("by and large"), QueryKind::Lookup);
        assert_eq!(classify("I went home."), QueryKind::Sentence);
        assert_eq!(
            classify("Eles fizeram tudo o que podiam"),
            QueryKind::Sentence
        );
        assert_eq!(classify("Done. Next"), QueryKind::Sentence);
    }
}
