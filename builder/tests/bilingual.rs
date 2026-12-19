//! Testes do pacote bilíngue `en-pt.sqlite`.
//!
//! Os normais geram `en.sqlite` e `pt.sqlite` dos dumps de amostra e um
//! `en-pt.sqlite` com um Tatoeba e um OPUS de mentira (arquivos pequenos
//! criados aqui, no mesmo formato dos reais). O marcado com `#[ignore]`
//! confere o pacote real em `data/`:
//!
//! ```text
//! cargo test -p builder --release --test bilingual -- --ignored --nocapture
//! ```

use builder::bilingual::{self, Corpus, Inputs};
use builder::corpus::TatoebaFiles;
use builder::default_data_dir;
use builder::pack::{self, SourceInfo};
use dict_core::{Bilingual, Language, Match};
use rusqlite::{Connection, OpenFlags};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn temp_dir(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "dicionario-bilingual-{}-{test}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn bz2(path: &Path, text: &str) {
    let mut enc = bzip2::write::BzEncoder::new(
        std::fs::File::create(path).unwrap(),
        bzip2::Compression::fast(),
    );
    enc.write_all(text.as_bytes()).unwrap();
    enc.finish().unwrap();
}

/// Tatoeba de mentira: frases em `id<TAB>idioma<TAB>texto` e vínculos
/// `por_id<TAB>eng_id`. As frases inglesas vão comprimidas com bzip2, como
/// no download real; as outras em texto puro (o leitor aceita os dois).
fn tatoeba(dir: &Path) -> TatoebaFiles {
    let eng = dir.join("eng_sentences.tsv.bz2");
    bz2(
        &eng,
        "1\teng\tI didn't hear anything.\n\
         2\teng\tIs there anything I can do?\n\
         3\teng\tI went home.\n\
         4\teng\tAnything can happen.\n\
         5\teng\tThis sentence has no Portuguese translation.\n",
    );
    let por = dir.join("por_sentences.tsv");
    std::fs::write(
        &por,
        "11\tpor\tNão ouvi nada.\n\
         12\tpor\tHá algo que eu possa fazer?\n\
         13\tpor\tEu fui para casa.\n\
         14\tpor\tQualquer coisa pode acontecer.\n",
    )
    .unwrap();
    let links = dir.join("por-eng_links.tsv");
    std::fs::write(&links, "11\t1\n12\t2\n13\t3\n14\t4\n99\t5\n").unwrap();
    TatoebaFiles { eng, por, links }
}

/// OPUS de mentira: um zip com os dois lados alinhados linha a linha.
fn opus(dir: &Path) -> PathBuf {
    let en = "I don't know anything.\n\
              - You didn't see anything?\n\
              Nobody said anything.\n\
              Do you want anything?\n\
              He went home.\n\
              ♪ anything at all ♪\n";
    let pt = "Não sei nada.\n\
              - Você não viu nada?\n\
              Ninguém disse nada.\n\
              Quer alguma coisa?\n\
              Ele foi para casa.\n\
              ♪ nada mesmo ♪\n";
    let path = dir.join("en-pt.txt.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, text) in [
        ("README", "OPUS\n"),
        ("OpenSubtitles.en-pt.en", en),
        ("OpenSubtitles.en-pt.pt", pt),
    ] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

/// Gera en.sqlite, pt.sqlite e en-pt.sqlite numa pasta temporária.
fn build_all(test: &str) -> (PathBuf, bilingual::Stats) {
    let dir = temp_dir(test);
    for lang in [Language::En, Language::Pt] {
        pack::build(
            &fixture(&format!("{}-sample.jsonl", lang.code())),
            &dir.join(format!("{}.sqlite", lang.code())),
            lang,
            &SourceInfo::default(),
        )
        .unwrap();
    }
    let inputs = Inputs {
        en: dir.join("en.sqlite"),
        pt: Some(dir.join("pt.sqlite")),
        corpora: vec![
            Corpus::Tatoeba(tatoeba(&dir)),
            Corpus::Moses {
                name: "OpenSubtitles".into(),
                zip: opus(&dir),
            },
        ],
    };
    let out = dir.join("en-pt.sqlite");
    let stats = bilingual::build(&inputs, &out).unwrap();
    assert!(!out.with_extension("sqlite.tmp").exists());
    (out, stats)
}

fn strings(conn: &Connection, sql: &str) -> Vec<String> {
    let mut st = conn.prepare(sql).unwrap();
    st.query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn anything_lists_pronoun_translations_by_frequency() {
    let (out, stats) = build_all("anything");
    assert_eq!(
        stats.pairs,
        [("Tatoeba".into(), 4), ("OpenSubtitles".into(), 6)]
    );
    assert_eq!(
        stats.reverse_translations, 1,
        "nada vem da edição portuguesa"
    );
    let conn = Connection::open(&out).unwrap();
    let words = strings(
        &conn,
        "SELECT t.word || ':' || t.freq FROM translations t JOIN entries e ON e.id = t.entry_id
         WHERE e.word = 'anything' AND e.pos = 'pron' ORDER BY t.position",
    );
    // nada: 1 no Tatoeba + 3 no OPUS (a linha com ♪ também conta para a
    // frequência, só não vira exemplo) = 5; empates na ordem do Wiktionary.
    assert_eq!(
        words,
        ["nada:5", "qualquer coisa:1", "algo:1", "alguma coisa:1"]
    );
}

#[test]
fn examples_prefer_tatoeba_and_skip_subtitle_marks() {
    let (out, _) = build_all("examples");
    let conn = Connection::open(&out).unwrap();
    let ex = strings(
        &conn,
        "SELECT text || ' | ' || translated || ' | ' || source FROM examples
         WHERE word_key = 'anything' AND translation = 'nada' ORDER BY id",
    );
    assert_eq!(
        ex,
        [
            "I didn't hear anything. | Não ouvi nada. | Tatoeba",
            "I don't know anything. | Não sei nada. | OpenSubtitles",
            "You didn't see anything? | Você não viu nada? | OpenSubtitles",
        ]
    );
}

#[test]
fn inflections_count_on_both_sides() {
    // "went" conta para "go" e "foi" conta para "ir" (flexões dos pacotes).
    let (out, _) = build_all("inflections");
    let conn = Connection::open(&out).unwrap();
    let go = strings(
        &conn,
        "SELECT t.word || ':' || t.freq FROM translations t JOIN entries e ON e.id = t.entry_id
         WHERE e.word = 'go' AND e.pos = 'verb' ORDER BY t.position",
    );
    assert_eq!(go.first().map(String::as_str), Some("ir:1"));
    let forms = strings(&conn, "SELECT lemma FROM forms WHERE form_key = 'went'");
    assert_eq!(forms, ["go"]);
}

#[test]
fn passes_the_phase_4_checks() {
    let (out, _) = build_all("validate");
    let conn = Connection::open(&out).unwrap();
    let results = bilingual::validate(&conn, false).unwrap();
    let failed: Vec<_> = results.iter().filter(|r| !r.ok).collect();
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn dict_core_reads_the_pack() {
    let (out, _) = build_all("dict-core");
    let b = Bilingual::open(&out).unwrap();
    assert_eq!(b.pack().file_name(), "en-pt.sqlite");

    let r = b.lookup("  Anything ").unwrap();
    assert_eq!(r.query, "Anything");
    let e = &r.entries[0];
    assert_eq!((e.word.as_str(), e.pos.as_str()), ("anything", "pron"));
    let words: Vec<&str> = e.translations.iter().map(|t| t.word.as_str()).collect();
    assert_eq!(&words[..3], ["nada", "qualquer coisa", "algo"]);
    assert_eq!(e.translations[0].examples.len(), 2);
    assert_eq!(
        e.translations[0].examples[0].translation.as_deref(),
        Some("Não ouvi nada.")
    );
    assert_eq!(
        e.translations[1].sense.as_deref(),
        Some("any thing of any kind")
    );

    let r = b.lookup("went").unwrap();
    assert_eq!(r.entries[0].word, "go");
    assert_eq!(r.entries[0].matched, Match::Inflection);
    assert_eq!(r.inflections[0].lemma, "go");

    assert!(b.lookup("xyzzy").unwrap().is_empty());
}

#[test]
fn needs_the_english_pack() {
    let dir = temp_dir("missing");
    let inputs = Inputs {
        en: dir.join("en.sqlite"),
        pt: None,
        corpora: Vec::new(),
    };
    assert!(bilingual::build(&inputs, &dir.join("en-pt.sqlite")).is_err());
}

/// O critério da fase 4 com o pacote real: "anything" mostra pronome:
/// nada, qualquer coisa, algo, com exemplos, e tudo em menos de 50 ms.
#[test]
#[ignore = "precisa do data/en-pt.sqlite gerado com `builder build en-pt`"]
fn real_pack_shows_anything_like_deepl() {
    let path = default_data_dir().join("en-pt.sqlite");
    assert!(path.is_file(), "{} não existe", path.display());
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let results = bilingual::validate(&conn, true).unwrap();
    for r in &results {
        println!("[{}] {}", if r.ok { "ok" } else { "FALHOU" }, r.description);
    }

    let b = Bilingual::open(&path).unwrap();
    for word in ["anything", "went", "run", "look up"] {
        let t = Instant::now();
        let r = b.lookup(word).unwrap();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        println!("\n{word}: {ms:.2} ms");
        for e in &r.entries {
            let list: Vec<String> = e
                .translations
                .iter()
                .take(6)
                .map(|t| format!("{} ({})", t.word, t.freq))
                .collect();
            println!("  {} ({}): {}", e.word, e.pos, list.join(", "));
            for t in e.translations.iter().take(3) {
                for x in &t.examples {
                    println!(
                        "      {} → {}",
                        x.text,
                        x.translation.as_deref().unwrap_or("")
                    );
                }
            }
        }
        assert!(ms < 50.0, "{word} levou {ms:.1} ms");
    }
    assert!(results.iter().all(|r| r.ok));
}
