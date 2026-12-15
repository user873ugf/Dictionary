use serde::{Deserialize, Serialize};

/// Idiomas que o app conhece.
///
/// Para adicionar um idioma (fase 8), basta incluir a variante aqui,
/// em [`Language::ALL`] e gerar o pacote correspondente com o `builder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Pt,
    En,
}

impl Language {
    /// Idiomas da primeira versão (v0.1). Decisão padrão: só PT e EN.
    pub const ALL: &'static [Language] = &[Language::Pt, Language::En];

    /// Código ISO 639-1, usado nos nomes dos pacotes (`pt.sqlite`).
    pub fn code(self) -> &'static str {
        match self {
            Language::Pt => "pt",
            Language::En => "en",
        }
    }

    /// Nome do idioma em português, para a interface.
    pub fn name_pt(self) -> &'static str {
        match self {
            Language::Pt => "Português",
            Language::En => "Inglês",
        }
    }

    pub fn from_code(code: &str) -> Option<Language> {
        Language::ALL
            .iter()
            .copied()
            .find(|l| l.code().eq_ignore_ascii_case(code.trim()))
    }
}

/// Um pacote de dicionário: monolíngue (`pt.sqlite`) ou bilíngue (`en-pt.sqlite`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DictionaryPack {
    pub source: Language,
    pub target: Language,
}

impl DictionaryPack {
    /// Pacotes previstos para a v0.1: PT→PT, EN→EN e EN→PT.
    pub const DEFAULT: &'static [DictionaryPack] = &[
        DictionaryPack::mono(Language::Pt),
        DictionaryPack::mono(Language::En),
        DictionaryPack::bilingual(Language::En, Language::Pt),
    ];

    pub const fn mono(lang: Language) -> Self {
        DictionaryPack {
            source: lang,
            target: lang,
        }
    }

    pub const fn bilingual(source: Language, target: Language) -> Self {
        DictionaryPack { source, target }
    }

    pub fn is_monolingual(self) -> bool {
        self.source == self.target
    }

    /// Nome do arquivo do pacote na pasta de dados do app.
    pub fn file_name(self) -> String {
        if self.is_monolingual() {
            format!("{}.sqlite", self.source.code())
        } else {
            format!("{}-{}.sqlite", self.source.code(), self.target.code())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_round_trip() {
        for &lang in Language::ALL {
            assert_eq!(Language::from_code(lang.code()), Some(lang));
        }
        assert_eq!(Language::from_code(" EN "), Some(Language::En));
        assert_eq!(Language::from_code("xx"), None);
    }

    #[test]
    fn pack_file_names_follow_the_plan() {
        let names: Vec<_> = DictionaryPack::DEFAULT
            .iter()
            .map(|p| p.file_name())
            .collect();
        assert_eq!(names, ["pt.sqlite", "en.sqlite", "en-pt.sqlite"]);
    }
}
