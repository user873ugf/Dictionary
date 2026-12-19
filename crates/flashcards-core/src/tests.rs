use std::collections::HashMap;

use dict_core::model::{Example, Sense};
use dict_core::{
    BilingualEntry, BilingualResult, Entry, Language, LookupResult, Match, WordTranslation,
};
use history_core::{NewEvent, Origin};

use super::*;

const DAY: u64 = 86_400_000;

/// Dicionário de mentira: texto → verso.
struct Fake(HashMap<&'static str, WordDetails>);

impl WordSource for Fake {
    fn word(&self, text: &str, _: Option<&str>) -> Option<WordDetails> {
        self.0.get(text.to_lowercase().as_str()).cloned()
    }
}

fn fake() -> Fake {
    let mut m = HashMap::new();
    m.insert(
        "went",
        WordDetails {
            lemma: Some("go".into()),
            pos: Some("verb".into()),
            lang: Some("en".into()),
            meaning: vec!["verbo: ir, andar".into()],
            example: Some("I went home — Eu fui para casa".into()),
        },
    );
    m.insert(
        "fazer",
        WordDetails {
            lemma: None,
            pos: Some("verb".into()),
            lang: Some("pt".into()),
            meaning: vec!["1. realizar".into(), "2. produzir".into()],
            example: None,
        },
    );
    Fake(m)
}

fn word(kind: Kind, text: &str) -> NewEvent {
    let mut e = NewEvent::new(kind, Origin::Popup, text);
    e.is_word = true;
    e
}

fn store() -> Store {
    let s = Store::in_memory().unwrap();
    s.record(&word(Kind::Lookup, "went"), DAY).unwrap();
    s.record(&word(Kind::Lookup, "went"), 2 * DAY).unwrap();
    s.record(&word(Kind::Lookup, "fazer"), 3 * DAY).unwrap();
    s.record(&word(Kind::Lookup, "xyzzy"), 3 * DAY).unwrap(); // sem verbete
    let mut t = NewEvent::new(Kind::Translation, Origin::TranslateTab, "I went home.");
    t.result = Some("Eu fui para casa.".into());
    t.lang = Some("en".into());
    s.record(&t, 4 * DAY).unwrap();
    let mut c = NewEvent::new(Kind::Correction, Origin::Checker, "concerteza");
    c.category = Some("spelling".into());
    c.rule = Some("MORFOLOGIK".into());
    c.message = Some("Possível erro de ortografia.".into());
    c.context = Some("Eu vou concerteza.".into());
    c.result = Some("com certeza".into());
    c.lang = Some("pt-BR".into());
    s.record(&c, 5 * DAY).unwrap();
    s
}

#[test]
fn builds_cards_from_every_source() {
    let s = store();
    let favs = [
        FavoriteItem {
            text: "went".into(),
            added: DAY,
        },
        FavoriteItem {
            text: "I went home.".into(),
            added: DAY,
        },
        FavoriteItem {
            text: "Nunca traduzida.".into(),
            added: DAY,
        },
    ];
    let set = build_cards(&s, &favs, &fake(), &ExportQuery::default()).unwrap();
    let fronts: Vec<_> = set.cards.iter().map(|c| c.front.as_str()).collect();
    assert_eq!(fronts, ["went", "fazer", "I went home.", "concerteza"]);
    // "xyzzy" (sem verbete) e a frase favorita nunca traduzida ficam de fora.
    assert_eq!(set.skipped, 2);

    let went = &set.cards[0];
    assert_eq!(went.back, "(go)\nverbo: ir, andar");
    assert_eq!(went.pos.as_deref(), Some("verb"));
    assert_eq!(went.count, 2);
    assert_eq!(went.source, Source::Lookups);
    assert_eq!(went.tags, ["favorito"]); // também é favorito: um cartão só
    assert_eq!(went.all_tags(), ["dicionario", "busca", "en", "favorito"]);

    assert_eq!(set.cards[2].back, "Eu fui para casa.");
    let err = &set.cards[3];
    assert_eq!(err.back, "✔ com certeza\nPossível erro de ortografia.");
    assert_eq!(err.example.as_deref(), Some("Eu vou concerteza."));
    assert_eq!(err.all_tags(), ["dicionario", "erro", "pt", "spelling"]);
}

#[test]
fn filters_by_source_period_count_and_limit() {
    let s = store();
    let q = |sources: Vec<Source>, since, min_count, limit| ExportQuery {
        sources,
        since,
        until: None,
        min_count,
        limit,
    };
    let only_errors = build_cards(&s, &[], &fake(), &q(vec![Source::Errors], None, 1, 10)).unwrap();
    assert_eq!(only_errors.cards.len(), 1);

    let recent = build_cards(
        &s,
        &[],
        &fake(),
        &q(vec![Source::Lookups], Some(3 * DAY), 1, 10),
    )
    .unwrap();
    assert_eq!(recent.cards.len(), 1);
    assert_eq!(recent.cards[0].front, "fazer");

    let frequent = build_cards(&s, &[], &fake(), &q(vec![Source::Lookups], None, 2, 10)).unwrap();
    assert_eq!(frequent.cards.len(), 1);
    assert_eq!(frequent.cards[0].front, "went");

    let limited = build_cards(&s, &[], &fake(), &q(vec![], None, 1, 2)).unwrap();
    assert_eq!(limited.cards.len(), 2);

    // Manual é ignorado; sem dicionário, só o que o histórico completa.
    let manual = build_cards(&s, &[], &NoWords, &q(vec![Source::Manual], None, 1, 10)).unwrap();
    assert!(manual.cards.is_empty());
    let no_dict = build_cards(&s, &[], &NoWords, &ExportQuery::default()).unwrap();
    let fronts: Vec<_> = no_dict.cards.iter().map(|c| c.front.as_str()).collect();
    assert_eq!(fronts, ["I went home.", "concerteza"]);
}

#[test]
fn query_deserializes_with_defaults() {
    let q: ExportQuery = serde_json_from(r#"{"sources":["lookups","errors"]}"#);
    assert_eq!(q.sources, [Source::Lookups, Source::Errors]);
    assert_eq!(q.min_count, 1);
    assert_eq!(q.limit, 500);
    let card: Card = serde_json_from(r#"{"front":"regra","back":"explicação"}"#);
    assert_eq!(card.source, Source::Manual);
    assert_eq!(card.example, None);
}

fn serde_json_from<T: serde::de::DeserializeOwned>(json: &str) -> T {
    serde_json::from_str(json).unwrap()
}

#[test]
fn anki_csv_has_headers_html_and_quotes() {
    let mut c = Card::new("a, \"b\"", "linha 1\nx < y & z");
    c.pos = Some("verb".into());
    c.lang = Some("en-US".into());
    c.source = Source::Lookups;
    c.tags = vec!["minha etiqueta".into()];
    let csv = to_csv(
        &[c.clone(), Card::new("#hashtag", "verso")],
        &CsvOptions {
            anki_header: true,
            deck: Some("Inglês::Vocabulário".into()),
        },
    );
    assert_eq!(
        csv,
        "#separator:Comma\n#html:true\n#deck:Inglês::Vocabulário\n\
         #columns:Frente,Verso,Exemplo,Classe,Etiquetas\n#tags column:5\n\
         \"a, \"\"b\"\"\",linha 1<br>x &lt; y &amp; z,,verbo,dicionario busca en minha_etiqueta\n\
         \"#hashtag\",verso,,,dicionario manual\n"
    );

    let plain = to_csv(
        &[c],
        &CsvOptions {
            anki_header: false,
            deck: None,
        },
    );
    assert_eq!(
        plain,
        "Frente,Verso,Exemplo,Classe,Etiquetas\n\
         \"a, \"\"b\"\"\",\"linha 1\nx < y & z\",,verbo,dicionario busca en minha_etiqueta\n"
    );
}

#[test]
fn decks_store_cards_without_repeating() {
    let d = Decks::in_memory().unwrap();
    let cards = vec![
        Card::new("went", "ir"),
        Card::new("Went ", "ir (de novo)"),
        Card::new("fazer", "realizar"),
        Card::new("", "sem frente"),
    ];
    let deck = d.create("Inglês", &cards, 10).unwrap();
    assert_eq!(deck.cards, 2);
    assert!(matches!(
        d.create(" inglês ", &[], 11),
        Err(Error::DuplicateName(_))
    ));
    assert!(matches!(d.create("  ", &[], 11), Err(Error::EmptyName)));

    let added = d
        .add_cards(
            deck.id,
            &[Card::new("fazer", "x"), Card::new("go", "ir")],
            20,
        )
        .unwrap();
    assert_eq!(added, 1);
    let other = d.create("Erros", &[Card::new("went", "ir")], 30).unwrap();
    let list = d.list().unwrap();
    assert_eq!(
        list.iter().map(|x| x.id).collect::<Vec<_>>(),
        [other.id, deck.id]
    );

    let saved = d.cards(deck.id).unwrap();
    assert_eq!(
        saved
            .iter()
            .map(|c| c.card.front.as_str())
            .collect::<Vec<_>>(),
        ["went", "fazer", "go"]
    );
    let mut edited = saved[1].card.clone();
    edited.back = "realizar, produzir".into();
    assert!(d.update_card(saved[1].id, &edited, 40).unwrap());
    // Trocar a frente para uma que já existe no baralho não muda nada.
    let mut dup = saved[2].card.clone();
    dup.front = "WENT".into();
    assert!(!d.update_card(saved[2].id, &dup, 41).unwrap());
    assert!(d.remove_card(saved[0].id, 42).unwrap());
    assert_eq!(d.cards(deck.id).unwrap().len(), 2);
    assert_eq!(d.get(deck.id).unwrap().updated, 42);

    let csv = d.deck_csv(deck.id, &CsvOptions::default()).unwrap();
    assert!(csv.contains("#deck:Inglês\n"));
    assert!(csv.contains("fazer,\"realizar, produzir\",,,dicionario manual\n"));

    assert!(matches!(
        d.rename(deck.id, "erros", 50),
        Err(Error::DuplicateName(_))
    ));
    assert_eq!(d.rename(deck.id, "Inglês 2", 50).unwrap().name, "Inglês 2");
    assert!(d.delete(deck.id).unwrap());
    assert!(matches!(d.cards(deck.id), Err(Error::NoDeck(_))));
    assert_eq!(d.list().unwrap().len(), 1);
}

#[test]
fn decks_survive_reopening() {
    let dir = std::env::temp_dir().join(format!("flashcards-{}", std::process::id()));
    let path = dir.join("decks.sqlite");
    {
        let d = Decks::open(&path).unwrap();
        d.create("A", &[Card::new("x", "y")], 1).unwrap();
    }
    let d = Decks::open(&path).unwrap();
    assert_eq!(d.list().unwrap()[0].cards, 1);
    drop(d);
    let _ = std::fs::remove_dir_all(&dir);
}

fn example(text: &str, tr: Option<&str>) -> Example {
    Example {
        text: text.into(),
        translation: tr.map(Into::into),
        source: None,
    }
}

#[test]
fn bilingual_result_becomes_translations_by_class() {
    let tr = |w: &str, ex: Vec<Example>| WordTranslation {
        word: w.into(),
        sense: None,
        tags: vec![],
        freq: 1,
        examples: ex,
    };
    let r = BilingualResult {
        source: Language::En,
        target: Language::Pt,
        query: "went".into(),
        entries: vec![
            BilingualEntry {
                id: 1,
                word: "go".into(),
                pos: "verb".into(),
                pos_title: None,
                matched: Match::Inflection,
                freq: 10,
                translations: vec![
                    tr("ir", vec![example("I went home", Some("Fui para casa"))]),
                    tr("andar", vec![]),
                ],
            },
            BilingualEntry {
                id: 2,
                word: "go".into(),
                pos: "noun".into(),
                pos_title: None,
                matched: Match::Inflection,
                freq: 1,
                translations: vec![tr("vez", vec![])],
            },
        ],
        inflections: vec![],
        elapsed_us: 0,
    };
    let d = from_bilingual(&r).unwrap();
    assert_eq!(d.lemma.as_deref(), Some("go"));
    assert_eq!(d.meaning, ["verbo: ir, andar", "substantivo: vez"]);
    assert_eq!(d.example.as_deref(), Some("I went home — Fui para casa"));
    assert_eq!(d.lang.as_deref(), Some("en"));
}

#[test]
fn lookup_result_becomes_numbered_definitions() {
    let sense = |g: &str, ex: Vec<Example>| Sense {
        id: 1,
        gloss: g.into(),
        tags: vec![],
        form_of: vec![],
        examples: ex,
        synonyms: vec![],
        antonyms: vec![],
    };
    let entry = |word: &str, form_of: bool, senses: Vec<Sense>| Entry {
        id: 1,
        word: word.into(),
        pos: "verb".into(),
        pos_title: Some("Verbo".into()),
        etymology: None,
        tags: vec![],
        is_form_of: form_of,
        matched: Match::Exact,
        senses,
        pronunciations: vec![],
        synonyms: vec![],
        antonyms: vec![],
        translations: vec![],
        thesaurus: vec![],
    };
    let r = LookupResult {
        language: Language::Pt,
        query: "fizeram".into(),
        corrected: None,
        entries: vec![
            entry("fizeram", true, vec![sense("flexão de fazer", vec![])]),
            entry(
                "fazer",
                false,
                vec![
                    sense("realizar", vec![example("fazer o bolo", None)]),
                    sense(" ", vec![]),
                    sense("produzir", vec![]),
                ],
            ),
        ],
        inflections: vec![],
        suggestions: vec![],
        elapsed_us: 0,
    };
    let d = from_lookup(&r).unwrap();
    assert_eq!(d.lemma.as_deref(), Some("fazer"));
    assert_eq!(d.meaning, ["1. realizar", "2. produzir"]);
    assert_eq!(d.example.as_deref(), Some("fazer o bolo"));
}
