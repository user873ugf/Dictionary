//! O que a busca devolve. Os tipos são serializados como estão para a
//! interface (`src/lib/api.ts` espelha estes campos).

use crate::Language;
use crate::index::Suggestion;
use serde::Serialize;

/// Como o verbete foi encontrado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Match {
    /// A palavra buscada é o próprio verbete.
    Exact,
    /// Veio pela tabela de flexões ("went" → "go").
    Inflection,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Example {
    pub text: String,
    pub translation: Option<String>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sense {
    pub id: i64,
    pub gloss: String,
    pub tags: Vec<String>,
    /// Lemas a que esta acepção remete ("simple past of go" → `["go"]`).
    pub form_of: Vec<String>,
    pub examples: Vec<Example>,
    pub synonyms: Vec<String>,
    pub antonyms: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pronunciation {
    pub ipa: Option<String>,
    pub audio_url: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Translation {
    pub lang: String,
    pub word: String,
    /// Acepção a que a tradução se refere, como o Wiktionary escreve.
    pub sense: Option<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Entry {
    pub id: i64,
    pub word: String,
    pub pos: String,
    pub pos_title: Option<String>,
    pub etymology: Option<String>,
    pub tags: Vec<String>,
    /// Verbete que só remete a outro ("went": "simple past of go").
    pub is_form_of: bool,
    #[serde(rename = "match")]
    pub matched: Match,
    pub senses: Vec<Sense>,
    pub pronunciations: Vec<Pronunciation>,
    /// Sinônimos e antônimos do verbete inteiro (os de uma acepção ficam nela).
    pub synonyms: Vec<String>,
    pub antonyms: Vec<String>,
    pub translations: Vec<Translation>,
    /// Sinônimos por sentido, do WordNet (tabela opcional `thesaurus`).
    pub thesaurus: Vec<SynonymGroup>,
}

/// Um grupo de sinônimos de um sentido da palavra (um *synset* do WordNet).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SynonymGroup {
    /// Definição curta do sentido.
    pub gloss: Option<String>,
    pub words: Vec<String>,
}

/// Uma forma da conjugação: "fizeram" com
/// `["plural", "third-person", "indicative", "past"]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerbForm {
    pub form: String,
    pub tags: Vec<String>,
}

/// As formas de um verbo. A interface monta as tabelas a partir das tags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Conjugation {
    pub language: Language,
    pub lemma: String,
    pub forms: Vec<VerbForm>,
    /// `false` quando o pacote não tem a tabela `verb_forms` e as formas
    /// vieram da tabela `forms`, que guarda cada forma uma vez só.
    pub complete: bool,
}

/// Uma flexão encontrada: "went" é "past" de "go" (verbo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Inflection {
    pub form: String,
    pub lemma: String,
    pub pos: String,
    pub tags: Vec<String>,
}

/// Resultado de uma consulta num pacote.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LookupResult {
    pub language: Language,
    /// O texto consultado, já normalizado.
    pub query: String,
    /// Quando não havia verbete e a busca usou a mesma palavra com acentos
    /// ("voce" → "você"), a palavra usada.
    pub corrected: Option<String>,
    /// Remissões curtas primeiro ("went: simple past of go"), depois os
    /// verbetes completos.
    pub entries: Vec<Entry>,
    pub inflections: Vec<Inflection>,
    /// "Você quis dizer", quando nada foi encontrado.
    pub suggestions: Vec<Suggestion>,
    pub elapsed_us: u64,
}

impl LookupResult {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Algum verbete completo (não só remissão)?
    pub fn has_full_entry(&self) -> bool {
        self.entries.iter().any(|e| !e.is_form_of)
    }
}

/// Uma acepção achada pela busca de texto completo.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TextHit {
    pub entry_id: i64,
    pub word: String,
    pub pos: String,
    pub gloss: String,
}

/// Sugestão do autocompletar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Completion {
    pub word: String,
    pub language: Language,
}

/// Uma tradução no dicionário bilíngue: "anything" (pronome) → "nada".
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WordTranslation {
    pub word: String,
    /// Acepção da palavra de origem a que a tradução se refere, como o
    /// Wiktionary escreve ("any thing of any kind").
    pub sense: Option<String>,
    pub tags: Vec<String>,
    /// Pares de frases dos corpora em que as duas palavras aparecem juntas.
    pub freq: u32,
    /// Frases de exemplo: `text` no idioma de origem, `translation` no outro.
    pub examples: Vec<Example>,
}

/// Uma palavra + classe gramatical no dicionário bilíngue.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BilingualEntry {
    pub id: i64,
    pub word: String,
    pub pos: String,
    pub pos_title: Option<String>,
    #[serde(rename = "match")]
    pub matched: Match,
    pub freq: u32,
    /// Já na ordem de exibição: as mais frequentes primeiro.
    pub translations: Vec<WordTranslation>,
}

/// Resultado de uma consulta num pacote bilíngue (`en-pt.sqlite`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BilingualResult {
    pub source: Language,
    pub target: Language,
    /// O texto consultado, já normalizado.
    pub query: String,
    /// Classes mais frequentes primeiro; verbetes exatos antes dos lemas
    /// achados por flexão.
    pub entries: Vec<BilingualEntry>,
    pub inflections: Vec<Inflection>,
    pub elapsed_us: u64,
}

impl BilingualResult {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}
