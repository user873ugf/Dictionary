//! Busca (fase 3) sobre pacotes gerados pelo builder.
//!
//! Os testes normais geram pacotes com os dumps de amostra de
//! `tests/fixtures` e rodam no CI. Os marcados com `#[ignore]` usam os
//! pacotes reais em `data/` e conferem o tempo (menos de 50 ms):
//!
//! ```text
//! cargo test -p builder --release --test search -- --ignored --nocapture
//! ```

use builder::default_data_dir;
use builder::pack::{self, SourceInfo};
use dict_core::index::cache_path;
use dict_core::{Dictionary, Language, Library, LookupResult, Match};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Gera o pacote de amostra de um idioma numa pasta temporária própria.
fn sample_pack(test: &str, lang: Language) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dicionario-busca-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let input = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{}-sample.jsonl", lang.code()));
    let out = dir.join(format!("{}.sqlite", lang.code()));
    pack::build(&input, &out, lang, &SourceInfo::default()).unwrap();
    out
}

fn sample(test: &str, lang: Language) -> Dictionary {
    Dictionary::open(&sample_pack(test, lang)).unwrap()
}

fn words(r: &LookupResult) -> Vec<String> {
    r.entries
        .iter()
        .map(|e| format!("{} {}", e.word, e.pos))
        .collect()
}

/// Primeiro verbete completo (não remissão).
fn main_entry(r: &LookupResult) -> &dict_core::Entry {
    r.entries
        .iter()
        .find(|e| !e.is_form_of)
        .expect("nenhum verbete completo")
}

#[test]
fn went_leads_to_go() {
    let en = sample("went", Language::En);
    let r = en.lookup("went").unwrap();
    let go = main_entry(&r);
    assert_eq!((go.word.as_str(), go.pos.as_str()), ("go", "verb"));
    assert_eq!(go.matched, Match::Inflection);
    assert!(r.inflections.iter().any(|i| i.lemma == "go"));
    // A remissão "went: simple past of go" vem antes, como nota curta.
    assert!(r.entries[0].is_form_of && r.entries[0].word == "went");
    // O verbete de "go" vem completo.
    assert!(!go.senses.is_empty());
    assert!(!go.pronunciations.is_empty() || !go.translations.is_empty());
}

#[test]
fn fizeram_leads_to_fazer() {
    let pt = sample("fizeram", Language::Pt);
    for query in ["fizeram", "Fizeram.", "  “fizeram” "] {
        let r = pt.lookup(query).unwrap();
        let fazer = main_entry(&r);
        assert_eq!(fazer.word, "fazer", "consulta {query:?}: {:?}", words(&r));
        assert_eq!(fazer.matched, Match::Inflection);
        assert!(
            fazer
                .synonyms
                .iter()
                .chain(fazer.senses.iter().flat_map(|s| &s.synonyms))
                .any(|s| s == "criar")
        );
    }
}

#[test]
fn conjugation_comes_from_verb_forms() {
    let en = sample("conjugation-en", Language::En);
    assert!(en.has_conjugation());
    let go = en.conjugation("go").unwrap().expect("go tem conjugação");
    assert!(go.complete);
    let forms: Vec<&str> = go.forms.iter().map(|f| f.form.as_str()).collect();
    assert_eq!(forms, ["goes", "going", "went", "gone"]);
    assert_eq!(go.forms[2].tags, ["past"]);
    // Substantivos e palavras que não existem não têm conjugação.
    assert!(en.conjugation("mouse").unwrap().is_none());
    assert!(en.conjugation("xyzzy").unwrap().is_none());

    let pt = sample("conjugation-pt", Language::Pt);
    let fazer = pt.conjugation("fazer").unwrap().unwrap();
    assert_eq!(fazer.forms[0].form, "fazendo");
    assert_eq!(fazer.forms[0].tags, ["gerund"]);
}

#[test]
fn old_packs_fall_back_to_the_forms_table() {
    let path = sample_pack("conjugation-old", Language::En);
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("DROP TABLE verb_forms; DROP TABLE thesaurus;")
            .unwrap();
    }
    let en = Dictionary::open(&path).unwrap();
    assert!(!en.has_conjugation() && !en.has_thesaurus());
    let go = en.conjugation("go").unwrap().unwrap();
    assert!(!go.complete);
    assert!(go.forms.iter().any(|f| f.form == "went"));
    // A busca continua funcionando sem as tabelas novas.
    assert!(main_entry(&en.lookup("went").unwrap()).thesaurus.is_empty());
}

#[test]
fn entries_carry_wordnet_synonyms() {
    let path = sample_pack("thesaurus", Language::En);
    {
        let mut conn = rusqlite::Connection::open(&path).unwrap();
        let xml = r#"<LexicalResource><Lexicon id="oewn">
<LexicalEntry id="e-go"><Lemma writtenForm="go" partOfSpeech="v"/><Sense id="1" synset="s1"/></LexicalEntry>
<LexicalEntry id="e-travel"><Lemma writtenForm="travel" partOfSpeech="v"/><Sense id="2" synset="s1"/></LexicalEntry>
<Synset id="s1" members="e-go e-travel" partOfSpeech="v"><Definition>change location</Definition></Synset>
</Lexicon></LexicalResource>"#;
        let t = builder::wordnet::parse(xml.as_bytes()).unwrap();
        builder::wordnet::write(&mut conn, &t).unwrap();
    }
    let en = Dictionary::open(&path).unwrap();
    let r = en.lookup("went").unwrap();
    let go = main_entry(&r);
    assert_eq!(go.thesaurus.len(), 1);
    assert_eq!(go.thesaurus[0].words, ["travel"]);
    assert_eq!(go.thesaurus[0].gloss.as_deref(), Some("change location"));
}

#[test]
fn exact_lemma_and_irregular_plural() {
    let en = sample("exact", Language::En);
    let r = en.lookup("Go").unwrap();
    assert_eq!(main_entry(&r).word, "go");
    assert_eq!(main_entry(&r).matched, Match::Exact);
    assert_eq!(main_entry(&en.lookup("mice").unwrap()).word, "mouse");
    assert_eq!(main_entry(&en.lookup("children").unwrap()).word, "child");
}

#[test]
fn typos_get_suggestions() {
    let en = sample("typo", Language::En);
    let r = en.lookup("mouce").unwrap();
    assert!(r.entries.is_empty());
    assert_eq!(
        r.suggestions.first().map(|s| s.word.as_str()),
        Some("mouse")
    );
    assert!(en.lookup("qwertyuiop").unwrap().suggestions.is_empty());
}

#[test]
fn autocomplete_prefers_lemmas() {
    let en = sample("complete", Language::En);
    let found = en.complete("go", 5);
    assert_eq!(found.first().map(String::as_str), Some("go"));
    assert!(found.iter().any(|w| w == "going"));
    assert!(en.complete("zzz", 5).is_empty());
}

#[test]
fn full_text_search_finds_definitions() {
    let pt = sample("fts", Language::Pt);
    let hits = pt.search_text("domicilio", 10).unwrap();
    assert_eq!(hits.first().map(|h| h.word.as_str()), Some("casa"));
    assert!(pt.search_text("\"", 10).unwrap().is_empty());
}

#[test]
fn library_searches_every_pack() {
    let en = sample_pack("lib-en", Language::En);
    let pt = sample_pack("lib-pt", Language::Pt);
    let dirs = [
        en.parent().unwrap().to_path_buf(),
        pt.parent().unwrap().to_path_buf(),
    ];
    let (lib, errors) = Library::open_dirs(&dirs);
    assert!(errors.is_empty());
    assert_eq!(lib.dictionaries().len(), 2);

    let r = lib.lookup("fizeram").unwrap();
    assert_eq!(r.len(), 1, "só o português acha");
    assert_eq!(r[0].language, Language::Pt);

    let r = lib.lookup("went").unwrap();
    assert_eq!(r[0].language, Language::En);

    // Nada encontrado: só os idiomas com sugestões; sem nenhuma, todos.
    let r = lib.lookup("mouce").unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].suggestions[0].word, "mouse");
    assert_eq!(lib.lookup("qwertyuiop").unwrap().len(), 2);
}

#[test]
fn word_index_is_cached_next_to_the_pack() {
    let path = sample_pack("cache", Language::En);
    let (words, folded) = cache_path(&path);
    assert!(!words.exists());
    let first = Dictionary::open(&path).unwrap();
    assert!(words.is_file() && folded.is_file());
    let second = Dictionary::open(&path).unwrap();
    assert_eq!(first.index().len(), second.index().len());
}

#[test]
fn lookup_is_fast_on_the_sample() {
    let en = sample("fast", Language::En);
    let t = Instant::now();
    for _ in 0..100 {
        en.lookup("went").unwrap();
    }
    assert!(t.elapsed() < Duration::from_millis(500));
}

// ---- Pacotes reais em data/ ----

fn real(lang: Language) -> Dictionary {
    let path = default_data_dir().join(format!("{}.sqlite", lang.code()));
    assert!(
        path.is_file(),
        "{} não existe; gere antes com `cargo run -p builder --release -- build {}`",
        path.display(),
        lang.code()
    );
    let t = Instant::now();
    let d = Dictionary::open(&path).unwrap();
    println!(
        "{} aberto em {:.0} ms ({} palavras no índice)",
        path.display(),
        t.elapsed().as_secs_f64() * 1000.0,
        d.index().len()
    );
    d
}

/// Roda a consulta, confere o lema e o tempo (menos de 50 ms).
fn check_real(d: &Dictionary, query: &str, lemma: &str) {
    let t = Instant::now();
    let r = d.lookup(query).unwrap();
    let elapsed = t.elapsed();
    println!(
        "{query:>12} → {:<30} {:>7.2} ms",
        words(&r).join(", ").chars().take(30).collect::<String>(),
        elapsed.as_secs_f64() * 1000.0
    );
    assert!(
        r.entries.iter().any(|e| e.word == lemma && !e.is_form_of),
        "\"{query}\" deveria levar a \"{lemma}\": {:?}",
        words(&r)
    );
    assert!(
        elapsed < Duration::from_millis(50),
        "\"{query}\" levou {elapsed:?}"
    );
}

/// Mede o pior caso de autocompletar, correção e FTS.
fn check_real_extras(d: &Dictionary, prefixes: &[&str], typo: &str, fts: &str) {
    for p in prefixes {
        let t = Instant::now();
        let found = d.complete(p, 10);
        let elapsed = t.elapsed();
        println!(
            "{p:>12} … {:<30} {:>7.2} ms",
            found.join(", ").chars().take(30).collect::<String>(),
            elapsed.as_secs_f64() * 1000.0
        );
        assert!(!found.is_empty());
        assert!(
            elapsed < Duration::from_millis(50),
            "autocompletar \"{p}\" levou {elapsed:?}"
        );
    }
    let t = Instant::now();
    let r = d.lookup(typo).unwrap();
    let elapsed = t.elapsed();
    let s: Vec<&str> = r.suggestions.iter().map(|s| s.word.as_str()).collect();
    println!(
        "{typo:>12} ? {:<30} {:>7.2} ms",
        s.join(", ").chars().take(30).collect::<String>(),
        elapsed.as_secs_f64() * 1000.0
    );
    assert!(
        elapsed < Duration::from_millis(50),
        "correção de \"{typo}\" levou {elapsed:?}"
    );
    let t = Instant::now();
    let hits = d.search_text(fts, 20).unwrap();
    println!(
        "{fts:>12} = {} acepções em {:.2} ms",
        hits.len(),
        t.elapsed().as_secs_f64() * 1000.0
    );
    assert!(!hits.is_empty());
}

#[test]
#[ignore = "precisa de data/en.sqlite gerado pelo builder"]
fn real_english_lookups() {
    let en = real(Language::En);
    check_real(&en, "went", "go");
    check_real(&en, "children", "child");
    check_real(&en, "mice", "mouse");
    check_real(&en, "better", "good");
    check_real(&en, "go", "go");
    check_real(&en, "anything", "anything");
    check_real_extras(&en, &["a", "s", "go", "recei"], "recieve", "small rodent");
}

#[test]
#[ignore = "precisa de data/pt.sqlite gerado pelo builder"]
fn real_portuguese_lookups() {
    let pt = real(Language::Pt);
    check_real(&pt, "fizeram", "fazer");
    check_real(&pt, "fiz", "fazer");
    check_real(&pt, "casas", "casa");
    check_real(&pt, "fazer", "fazer");
    check_real(&pt, "voce", "você");
    check_real_extras(&pt, &["a", "c", "faz", "aca"], "fazre", "moradia");
}
