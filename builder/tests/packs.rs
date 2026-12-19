//! Testes da geração dos pacotes.
//!
//! Os testes normais usam os dumps de amostra em `tests/fixtures` (registros
//! no formato do kaikki.org) e rodam no CI. Os marcados com `#[ignore]`
//! conferem os pacotes reais em `data/` e rodam com:
//!
//! ```text
//! cargo test -p builder --release -- --ignored
//! ```

use builder::pack::{self, SourceInfo, Stats};
use builder::{default_data_dir, validate};
use dict_core::Language;
use flate2::Compression;
use flate2::write::GzEncoder;
use rusqlite::{Connection, OpenFlags};
use std::io::Write;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

/// Pasta temporária própria de cada teste.
fn temp_dir(test: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("dicionario-builder-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn build_fixture(test: &str, lang: Language, gzip: bool) -> (Connection, Stats) {
    let dir = temp_dir(test);
    let src = fixture(&format!("{}-sample.jsonl", lang.code()));
    let input = if gzip {
        let gz = dir.join("dump.jsonl.gz");
        let mut enc = GzEncoder::new(std::fs::File::create(&gz).unwrap(), Compression::fast());
        enc.write_all(&std::fs::read(&src).unwrap()).unwrap();
        enc.finish().unwrap();
        gz
    } else {
        src
    };
    let out = dir.join(format!("{}.sqlite", lang.code()));
    let stats = pack::build(&input, &out, lang, &SourceInfo::default()).unwrap();
    assert!(
        !out.with_extension("sqlite.tmp").exists(),
        "o temporário deve sumir"
    );
    (Connection::open(&out).unwrap(), stats)
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

fn strings(conn: &Connection, sql: &str) -> Vec<String> {
    let mut st = conn.prepare(sql).unwrap();
    st.query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn assert_known_words(conn: &Connection, lang: Language, full: bool) {
    let results = validate::run(conn, lang, full).unwrap();
    let failed: Vec<_> = results
        .iter()
        .filter(|r| !r.ok)
        .map(|r| &r.description)
        .collect();
    assert!(failed.is_empty(), "checagens que falharam: {failed:#?}");
}

#[test]
fn english_sample_passes_known_word_checks() {
    let (conn, stats) = build_fixture("en", Language::En, false);
    assert_known_words(&conn, Language::En, false);
    // A linha cortada no fim do arquivo é pulada, não derruba a geração.
    assert_eq!(stats.bad_lines, 1);
}

#[test]
fn portuguese_sample_passes_known_word_checks_from_gzip() {
    let (conn, _) = build_fixture("pt-gz", Language::Pt, true);
    assert_known_words(&conn, Language::Pt, false);
}

#[test]
fn skips_names_other_languages_and_empty_senses() {
    let (conn, _) = build_fixture("skips", Language::En, false);
    let words = strings(&conn, "SELECT word FROM entries ORDER BY word");
    assert_eq!(
        words,
        ["anything", "child", "foos", "go", "mice", "mouse", "went"]
    );
}

#[test]
fn forms_only_point_to_existing_lemmas() {
    let (en, _) = build_fixture("forms-en", Language::En, false);
    // "foos" remete a "foo", que não existe; "went" também remete a "wend".
    assert_eq!(
        count(
            &en,
            "SELECT count(*) FROM forms WHERE lemma IN ('foo', 'wend')"
        ),
        0
    );
    // A forma canônica e a própria palavra não viram flexão.
    assert_eq!(
        count(&en, "SELECT count(*) FROM forms WHERE form = lemma"),
        0
    );
    let went = strings(
        &en,
        "SELECT tags FROM forms WHERE form_key = 'went' AND lemma = 'go' ORDER BY tags",
    );
    assert!(went.iter().any(|t| t.contains("past")), "{went:?}");

    let (pt, _) = build_fixture("forms-pt", Language::Pt, false);
    // Remissão quebrada do Wiktionary ("modo indicativo") e lema ausente ("ser").
    assert_eq!(
        strings(&pt, "SELECT lemma FROM forms WHERE form_key = 'fizeram'"),
        ["fazer"]
    );
    assert_eq!(
        strings(&pt, "SELECT lemma FROM forms WHERE form_key = 'foi'"),
        ["ir"]
    );
    assert_eq!(
        count(&pt, "SELECT is_form_of FROM entries WHERE word = 'casas'"),
        1
    );
    assert_eq!(
        count(&pt, "SELECT is_form_of FROM entries WHERE word = 'casa'"),
        0
    );
}

#[test]
fn examples_prefer_usage_sentences_and_are_capped() {
    let (conn, _) = build_fixture("examples", Language::En, false);
    let first = strings(
        &conn,
        "SELECT x.text FROM examples x JOIN senses s ON s.id = x.sense_id JOIN entries e ON e.id = s.entry_id
         WHERE e.word = 'go' AND s.position = 0 ORDER BY x.id",
    );
    assert_eq!(first.len(), pack::MAX_EXAMPLES_PER_SENSE);
    assert!(first.iter().all(|t| !t.contains("quotation")), "{first:?}");
    // O exemplo de 500 caracteres da segunda acepção é longo demais.
    assert_eq!(
        count(
            &conn,
            "SELECT count(*) FROM examples x JOIN senses s ON s.id = x.sense_id WHERE s.position = 1"
        ),
        0
    );
}

#[test]
fn nested_glosses_keep_the_specific_one_and_order() {
    let (conn, _) = build_fixture("senses", Language::En, false);
    let glosses = strings(
        &conn,
        "SELECT s.gloss FROM senses s JOIN entries e ON e.id = s.entry_id WHERE e.word = 'go' ORDER BY s.position",
    );
    assert_eq!(
        glosses,
        [
            "To move through space (especially to or through a place).",
            "Of a machine, to work."
        ]
    );
}

#[test]
fn translations_keep_only_app_languages_and_map_senses() {
    let (en, _) = build_fixture("tr-en", Language::En, false);
    assert_eq!(
        count(&en, "SELECT count(*) FROM translations WHERE lang <> 'pt'"),
        0
    );

    let (pt, _) = build_fixture("tr-pt", Language::Pt, false);
    assert_eq!(
        count(&pt, "SELECT count(*) FROM translations WHERE lang <> 'en'"),
        0
    );
    // sense_index 1 (número) e "2" (texto) apontam a acepção certa.
    let mapped = strings(
        &pt,
        "SELECT t.word || ':' || s.position FROM translations t JOIN senses s ON s.id = t.sense_id
         JOIN entries e ON e.id = t.entry_id WHERE e.word = 'fazer' ORDER BY t.id",
    );
    assert_eq!(mapped, ["make:0", "do:1"]);
}

#[test]
fn pronunciations_skip_xsampa_and_keep_mp3_audio() {
    let (pt, _) = build_fixture("pron-pt", Language::Pt, false);
    assert_eq!(
        strings(
            &pt,
            "SELECT p.ipa FROM pronunciations p JOIN entries e ON e.id = p.entry_id WHERE e.word = 'casa'"
        ),
        ["/ˈka.zɐ/"]
    );
    let (en, _) = build_fixture("pron-en", Language::En, false);
    let audio = strings(
        &en,
        "SELECT audio_url FROM pronunciations WHERE audio_url IS NOT NULL",
    );
    assert_eq!(audio.len(), 1);
    assert!(audio[0].ends_with(".mp3"));
    // "/wɛnt/" aparece com UK e US no dump, mas entra uma vez só.
    assert_eq!(
        count(
            &en,
            "SELECT count(*) FROM pronunciations WHERE ipa = '/wɛnt/'"
        ),
        1
    );
}

#[test]
fn full_text_search_ignores_accents() {
    let (pt, _) = build_fixture("fts", Language::Pt, false);
    let hits = strings(
        &pt,
        "SELECT e.word FROM senses_fts f JOIN senses s ON s.id = f.rowid JOIN entries e ON e.id = s.entry_id
         WHERE senses_fts MATCH 'domicilio'",
    );
    assert_eq!(hits, ["casa"]);
}

#[test]
fn meta_describes_the_pack() {
    let (conn, stats) = build_fixture("meta", Language::Pt, false);
    let get = |k: &str| -> String {
        conn.query_row("SELECT value FROM meta WHERE key = ?1", [k], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(get("language"), "pt");
    assert_eq!(get("license"), "CC BY-SA 4.0");
    assert_eq!(get("entries"), stats.entries.to_string());
}

// ---- Pacotes reais (gerados com `builder build all`) ----

fn real_pack(lang: Language) -> Connection {
    let path = default_data_dir().join(format!("{}.sqlite", lang.code()));
    assert!(
        path.is_file(),
        "{} não existe; gere antes com `cargo run -p builder --release -- build {}`",
        path.display(),
        lang.code()
    );
    Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap()
}

#[test]
#[ignore = "precisa de data/en.sqlite gerado pelo builder"]
fn real_english_pack_has_known_words() {
    assert_known_words(&real_pack(Language::En), Language::En, true);
}

#[test]
#[ignore = "precisa de data/pt.sqlite gerado pelo builder"]
fn real_portuguese_pack_has_known_words() {
    assert_known_words(&real_pack(Language::Pt), Language::Pt, true);
}

#[test]
fn keeps_the_full_conjugation_of_verbs() {
    let (conn, stats) = build_fixture("verb-forms", Language::Pt, false);
    assert!(stats.verb_forms > 0);
    // Ao contrário de `forms`, a tabela guarda as formas na ordem e com as tags.
    let rows = strings(
        &conn,
        "SELECT form || ' ' || coalesce(tags, '') FROM verb_forms WHERE lemma = 'fazer' ORDER BY position",
    );
    assert_eq!(
        rows,
        [
            "fazendo [\"gerund\"]",
            "feito [\"participle\"]",
            "faço [\"singular\",\"first-person\",\"indicative\"]"
        ]
    );
    // Remissões ("fizeram") não têm conjugação própria.
    assert_eq!(
        count(
            &conn,
            "SELECT count(*) FROM verb_forms WHERE lemma = 'fizeram'"
        ),
        0
    );
}

#[test]
fn upgrade_adds_verb_forms_to_an_old_pack() {
    let (mut conn, stats) = build_fixture("upgrade", Language::Pt, false);
    conn.execute_batch("DROP TABLE verb_forms;").unwrap();
    let n = pack::upgrade_verb_forms(
        &mut conn,
        pack::open_jsonl(&fixture("pt-sample.jsonl")).unwrap(),
        Language::Pt,
    )
    .unwrap();
    assert_eq!(n, stats.verb_forms);
    // Rodar de novo não duplica.
    let again = pack::upgrade_verb_forms(
        &mut conn,
        pack::open_jsonl(&fixture("pt-sample.jsonl")).unwrap(),
        Language::Pt,
    )
    .unwrap();
    assert_eq!(again, n);
    assert_eq!(count(&conn, "SELECT count(*) FROM verb_forms"), n as i64);
}
