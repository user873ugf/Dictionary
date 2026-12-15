//! Validação de um pacote gerado com palavras conhecidas.
//!
//! As mesmas checagens rodam no fim de `builder build`, no comando
//! `builder validate` e nos testes (com os dumps de amostra em
//! `builder/tests/fixtures` e, com `--ignored`, com os pacotes reais).

use anyhow::Result;
use dict_core::Language;
use dict_core::schema::SCHEMA_VERSION;
use rusqlite::{Connection, OptionalExtension, params};

#[derive(Debug, Clone, Copy)]
pub enum Check {
    /// Existe o verbete com essa classe gramatical.
    Entry {
        word: &'static str,
        pos: &'static str,
    },
    /// A flexão leva ao lema ("went" → "go").
    Form {
        form: &'static str,
        lemma: &'static str,
    },
    /// Alguma pronúncia do verbete contém esse trecho de IPA.
    Ipa {
        word: &'static str,
        contains: &'static str,
    },
    /// O verbete tem áudio.
    Audio { word: &'static str },
    /// O verbete tem essa tradução.
    Translation {
        word: &'static str,
        lang: &'static str,
        text: &'static str,
    },
    /// O verbete tem esse sinônimo.
    Synonym {
        word: &'static str,
        other: &'static str,
    },
    /// O verbete tem pelo menos uma frase de exemplo.
    Example { word: &'static str },
    /// A busca de texto completo (FTS5) acha uma acepção do verbete.
    FullText {
        query: &'static str,
        word: &'static str,
    },
}

impl Check {
    pub fn describe(&self) -> String {
        match self {
            Check::Entry { word, pos } => format!("verbete \"{word}\" ({pos})"),
            Check::Form { form, lemma } => format!("flexão \"{form}\" → \"{lemma}\""),
            Check::Ipa { word, contains } => format!("IPA de \"{word}\" contém {contains}"),
            Check::Audio { word } => format!("áudio de \"{word}\""),
            Check::Translation { word, lang, text } => {
                format!("tradução de \"{word}\" para {lang}: \"{text}\"")
            }
            Check::Synonym { word, other } => format!("sinônimo de \"{word}\": \"{other}\""),
            Check::Example { word } => format!("exemplo em \"{word}\""),
            Check::FullText { query, word } => format!("busca de texto {query} acha \"{word}\""),
        }
    }

    fn passes(&self, conn: &Connection) -> rusqlite::Result<bool> {
        let exists = |sql: &str, p: &[&dyn rusqlite::ToSql]| -> rusqlite::Result<bool> {
            Ok(conn.query_row(sql, p, |_| Ok(())).optional()?.is_some())
        };
        match *self {
            Check::Entry { word, pos } => exists(
                "SELECT 1 FROM entries WHERE word = ?1 AND pos = ?2 AND is_form_of = 0",
                params![word, pos],
            ),
            Check::Form { form, lemma } => exists(
                "SELECT 1 FROM forms WHERE form_key = lower(?1) AND lemma = ?2",
                params![form, lemma],
            ),
            Check::Ipa { word, contains } => exists(
                "SELECT 1 FROM pronunciations p JOIN entries e ON e.id = p.entry_id
                 WHERE e.word = ?1 AND instr(p.ipa, ?2) > 0",
                params![word, contains],
            ),
            Check::Audio { word } => exists(
                "SELECT 1 FROM pronunciations p JOIN entries e ON e.id = p.entry_id
                 WHERE e.word = ?1 AND p.audio_url LIKE 'https://%'",
                params![word],
            ),
            Check::Translation { word, lang, text } => exists(
                "SELECT 1 FROM translations t JOIN entries e ON e.id = t.entry_id
                 WHERE e.word = ?1 AND t.lang = ?2 AND t.word = ?3",
                params![word, lang, text],
            ),
            Check::Synonym { word, other } => exists(
                "SELECT 1 FROM relations r JOIN entries e ON e.id = r.entry_id
                 WHERE e.word = ?1 AND r.kind = 'synonym' AND r.word = ?2",
                params![word, other],
            ),
            Check::Example { word } => exists(
                "SELECT 1 FROM examples x JOIN senses s ON s.id = x.sense_id JOIN entries e ON e.id = s.entry_id
                 WHERE e.word = ?1",
                params![word],
            ),
            Check::FullText { query, word } => exists(
                "SELECT 1 FROM senses_fts f JOIN senses s ON s.id = f.rowid JOIN entries e ON e.id = s.entry_id
                 WHERE senses_fts MATCH ?1 AND e.word = ?2",
                params![query, word],
            ),
        }
    }
}

/// Palavras conhecidas que todo pacote do idioma precisa ter. Conferidas
/// contra os dados do kaikki.org (dumps de outubro/dezembro de 2026).
pub fn known_words(lang: Language) -> &'static [Check] {
    use Check::*;
    match lang {
        Language::En => &[
            Entry {
                word: "go",
                pos: "verb",
            },
            Entry {
                word: "anything",
                pos: "pron",
            },
            Entry {
                word: "mouse",
                pos: "noun",
            },
            Form {
                form: "went",
                lemma: "go",
            },
            Form {
                form: "goes",
                lemma: "go",
            },
            Form {
                form: "mice",
                lemma: "mouse",
            },
            Form {
                form: "children",
                lemma: "child",
            },
            Ipa {
                word: "go",
                contains: "ɡəʊ",
            },
            Ipa {
                word: "went",
                contains: "wɛnt",
            },
            Audio { word: "go" },
            Translation {
                word: "go",
                lang: "pt",
                text: "ir",
            },
            Translation {
                word: "anything",
                lang: "pt",
                text: "qualquer coisa",
            },
            Synonym {
                word: "go",
                other: "move",
            },
            Example { word: "go" },
            FullText {
                query: "\"move through space\"",
                word: "go",
            },
        ],
        Language::Pt => &[
            Entry {
                word: "fazer",
                pos: "verb",
            },
            Entry {
                word: "casa",
                pos: "noun",
            },
            Entry {
                word: "ir",
                pos: "verb",
            },
            Form {
                form: "fizeram",
                lemma: "fazer",
            },
            Form {
                form: "faço",
                lemma: "fazer",
            },
            Form {
                form: "casas",
                lemma: "casa",
            },
            Form {
                form: "foi",
                lemma: "ir",
            },
            Ipa {
                word: "casa",
                contains: "ˈka.zɐ",
            },
            Translation {
                word: "casa",
                lang: "en",
                text: "house",
            },
            Synonym {
                word: "bonito",
                other: "belo",
            },
            Example { word: "casa" },
            FullText {
                query: "moradia",
                word: "casa",
            },
        ],
    }
}

/// Mínimo de verbetes de um pacote completo (os dumps reais têm bem mais:
/// ~1 milhão em inglês, ~400 mil em português).
pub fn min_entries(lang: Language) -> u64 {
    match lang {
        Language::En => 500_000,
        Language::Pt => 100_000,
    }
}

#[derive(Debug)]
pub struct Outcome {
    pub description: String,
    pub ok: bool,
}

/// Roda todas as checagens. `full` inclui o mínimo de verbetes, que só faz
/// sentido no pacote gerado do dump completo.
pub fn run(conn: &Connection, lang: Language, full: bool) -> Result<Vec<Outcome>> {
    let mut out = Vec::new();
    let meta = |key: &str| -> rusqlite::Result<Option<String>> {
        conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()
    };
    out.push(Outcome {
        description: format!("esquema versão {SCHEMA_VERSION}"),
        ok: meta("schema_version")?.as_deref() == Some(&SCHEMA_VERSION.to_string()),
    });
    out.push(Outcome {
        description: format!("idioma {}", lang.code()),
        ok: meta("language")?.as_deref() == Some(lang.code()),
    });
    if full {
        let n = conn.query_row("SELECT count(*) FROM entries", [], |r| r.get::<_, i64>(0))? as u64;
        out.push(Outcome {
            description: format!("pelo menos {} verbetes (tem {n})", min_entries(lang)),
            ok: n >= min_entries(lang),
        });
    }
    for check in known_words(lang) {
        out.push(Outcome {
            description: check.describe(),
            ok: check.passes(conn)?,
        });
    }
    Ok(out)
}
