//! Esquema dos pacotes SQLite (`en.sqlite`, `pt.sqlite`...).
//!
//! O `builder` cria os pacotes com [`SCHEMA_SQL`] e a busca
//! ([`crate::Dictionary`]) lê as mesmas tabelas. Mudou o esquema? Suba
//! [`SCHEMA_VERSION`] para o app recusar pacotes antigos em vez de ler
//! dados errados.
//!
//! Tabelas:
//!
//! - `meta`: chave/valor com versão do esquema, idioma, fonte, data e licença.
//! - `entries`: um verbete por palavra e classe gramatical. `word_key` é a
//!   chave de busca ([`lookup_key`]). `is_form_of` marca verbetes que só
//!   remetem a outro ("went" → "go").
//! - `senses`: as acepções de cada verbete, na ordem do Wiktionary.
//! - `examples`: frases de exemplo de cada acepção (com tradução, se houver).
//! - `translations`: traduções de um verbete (ou de uma acepção) para os
//!   outros idiomas do app.
//! - `relations`: sinônimos e antônimos.
//! - `forms`: flexão para lema ("fizeram" → "fazer"). Só entram lemas que
//!   existem em `entries`.
//! - `pronunciations`: IPA e URL do áudio (Wikimedia Commons).
//! - `senses_fts`: índice FTS5 sem conteúdo sobre definições e exemplos;
//!   o `rowid` é o `senses.id`.
//!
//! Tabelas opcionais ([`EXTRAS_SQL`]), que o app usa quando existem e
//! ignora em pacotes antigos (por isso não mudam [`SCHEMA_VERSION`]):
//!
//! - `verb_forms`: a conjugação completa de cada verbo, na ordem da tabela
//!   do Wiktionary e com as tags de cada forma. Diferente de `forms`, guarda
//!   a mesma forma várias vezes quando ela ocupa várias casas ("faça" é
//!   presente do subjuntivo na 1.ª e na 3.ª pessoa) e também as iguais ao
//!   infinitivo.
//! - `thesaurus`: grupos de sinônimos por sentido (os *synsets* do Open
//!   English WordNet), com uma definição curta de cada grupo.
//!
//! O esquema dos pacotes bilíngues (`en-pt.sqlite`) é outro:
//! [`BILINGUAL_SCHEMA_SQL`].
//!
//! Tags são guardadas como array JSON (`["plural","feminine"]`).

/// Versão do esquema gravada em `meta.schema_version`.
pub const SCHEMA_VERSION: u32 = 1;

/// SQL que cria todas as tabelas e índices de um pacote vazio.
pub const SCHEMA_SQL: &str = r#"
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE entries (
    id         INTEGER PRIMARY KEY,
    word       TEXT NOT NULL,
    word_key   TEXT NOT NULL,
    pos        TEXT NOT NULL,
    pos_title  TEXT,
    etymology  TEXT,
    tags       TEXT,
    is_form_of INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE senses (
    id       INTEGER PRIMARY KEY,
    entry_id INTEGER NOT NULL REFERENCES entries(id),
    position INTEGER NOT NULL,
    gloss    TEXT NOT NULL,
    tags     TEXT,
    form_of  TEXT
);

CREATE TABLE examples (
    id          INTEGER PRIMARY KEY,
    sense_id    INTEGER NOT NULL REFERENCES senses(id),
    text        TEXT NOT NULL,
    translation TEXT,
    source      TEXT
);

CREATE TABLE translations (
    id       INTEGER PRIMARY KEY,
    entry_id INTEGER NOT NULL REFERENCES entries(id),
    sense_id INTEGER REFERENCES senses(id),
    sense    TEXT,
    lang     TEXT NOT NULL,
    word     TEXT NOT NULL,
    tags     TEXT
);

CREATE TABLE relations (
    id       INTEGER PRIMARY KEY,
    entry_id INTEGER NOT NULL REFERENCES entries(id),
    sense_id INTEGER REFERENCES senses(id),
    kind     TEXT NOT NULL CHECK (kind IN ('synonym', 'antonym')),
    word     TEXT NOT NULL
);

CREATE TABLE forms (
    form_key TEXT NOT NULL,
    form     TEXT NOT NULL,
    lemma    TEXT NOT NULL,
    pos      TEXT NOT NULL,
    tags     TEXT,
    PRIMARY KEY (form_key, lemma, pos)
) WITHOUT ROWID;

CREATE TABLE pronunciations (
    id        INTEGER PRIMARY KEY,
    entry_id  INTEGER NOT NULL REFERENCES entries(id),
    ipa       TEXT,
    audio_url TEXT,
    tags      TEXT
);

CREATE VIRTUAL TABLE senses_fts USING fts5(
    gloss,
    examples,
    content = '',
    tokenize = 'unicode61 remove_diacritics 2'
);
"#;

/// Índices criados depois da carga (inserir sem índice é bem mais rápido).
pub const INDEXES_SQL: &str = r#"
CREATE INDEX entries_word_key ON entries(word_key);
CREATE INDEX entries_word ON entries(word);
CREATE INDEX senses_entry ON senses(entry_id);
CREATE INDEX examples_sense ON examples(sense_id);
CREATE INDEX translations_entry ON translations(entry_id);
CREATE INDEX translations_word ON translations(lang, word);
CREATE INDEX relations_entry ON relations(entry_id);
CREATE INDEX pronunciations_entry ON pronunciations(entry_id);
CREATE INDEX forms_lemma ON forms(lemma);
"#;

/// Tabelas opcionais de um pacote monolíngue (veja o começo do módulo).
/// `IF NOT EXISTS` deixa o `builder upgrade` acrescentá-las a um pacote
/// antigo.
pub const EXTRAS_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS verb_forms (
    lemma    TEXT NOT NULL,
    position INTEGER NOT NULL,
    form     TEXT NOT NULL,
    tags     TEXT
);
CREATE INDEX IF NOT EXISTS verb_forms_lemma ON verb_forms(lemma, position);

CREATE TABLE IF NOT EXISTS thesaurus (
    word_key TEXT NOT NULL,
    pos      TEXT NOT NULL,
    position INTEGER NOT NULL,
    gloss    TEXT,
    words    TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS thesaurus_word ON thesaurus(word_key, pos, position);
"#;

/// Versão do esquema dos pacotes bilíngues (`en-pt.sqlite`), gravada em
/// `meta.schema_version` junto com `meta.kind = 'bilingual'`.
pub const BILINGUAL_SCHEMA_VERSION: u32 = 1;

/// Esquema de um pacote bilíngue (`en-pt.sqlite`), gerado pelo `builder` a
/// partir do `en.sqlite`, do `pt.sqlite` e dos corpora paralelos.
///
/// - `meta`: como nos monolíngues, mais `kind`, `source_language` e
///   `target_language`.
/// - `entries`: palavra do idioma de origem + classe gramatical, só as que
///   têm tradução. `freq` soma as ocorrências das traduções nos corpora.
/// - `translations`: as traduções de cada verbete já na ordem de exibição
///   (`position`): as mais frequentes nos corpora primeiro, depois as que
///   não apareceram, na ordem do Wiktionary. `sense` é a acepção a que a
///   tradução se refere ("any thing of any kind").
/// - `examples`: pares de frases (origem, tradução) em que a palavra e a
///   tradução aparecem juntas; a chave é (`word_key`, `translation`), então
///   valem para todas as classes da palavra.
/// - `forms`: flexão para lema, copiada do pacote monolíngue de origem
///   ("went" → "go").
pub const BILINGUAL_SCHEMA_SQL: &str = r#"
CREATE TABLE meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE entries (
    id        INTEGER PRIMARY KEY,
    word      TEXT NOT NULL,
    word_key  TEXT NOT NULL,
    pos       TEXT NOT NULL,
    pos_title TEXT,
    freq      INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE translations (
    id       INTEGER PRIMARY KEY,
    entry_id INTEGER NOT NULL REFERENCES entries(id),
    position INTEGER NOT NULL,
    word     TEXT NOT NULL,
    sense    TEXT,
    tags     TEXT,
    freq     INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE examples (
    id          INTEGER PRIMARY KEY,
    word_key    TEXT NOT NULL,
    translation TEXT NOT NULL,
    text        TEXT NOT NULL,
    translated  TEXT NOT NULL,
    source      TEXT
);

CREATE TABLE forms (
    form_key TEXT NOT NULL,
    form     TEXT NOT NULL,
    lemma    TEXT NOT NULL,
    pos      TEXT NOT NULL,
    tags     TEXT,
    PRIMARY KEY (form_key, lemma, pos)
) WITHOUT ROWID;
"#;

/// Índices do pacote bilíngue, criados depois da carga.
pub const BILINGUAL_INDEXES_SQL: &str = r#"
CREATE INDEX entries_word_key ON entries(word_key);
CREATE INDEX entries_word ON entries(word);
CREATE INDEX translations_entry ON translations(entry_id, position);
CREATE INDEX examples_pair ON examples(word_key, translation);
"#;

/// Chave de busca de uma palavra: sem espaços nas pontas, espaços internos
/// colapsados e tudo em minúsculas. Acentos são mantidos ("é" ≠ "e").
pub fn lookup_key(word: &str) -> String {
    word.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_key_lowercases_and_keeps_accents() {
        assert_eq!(lookup_key("  Fizeram "), "fizeram");
        assert_eq!(lookup_key("Guarda-Chuva"), "guarda-chuva");
        assert_eq!(lookup_key("look \t UP"), "look up");
        assert_eq!(lookup_key("É"), "é");
    }
}
