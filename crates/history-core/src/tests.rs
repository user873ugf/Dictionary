use super::*;

const DAY: u64 = 86_400_000;

fn word(kind: Kind, text: &str) -> NewEvent {
    let mut e = NewEvent::new(kind, Origin::Popup, text);
    e.is_word = true;
    e
}

fn correction(error: &str, category: &str, rule: &str, fix: Option<&str>) -> NewEvent {
    let mut e = NewEvent::new(Kind::Correction, Origin::Checker, error);
    e.category = Some(category.into());
    e.rule = Some(rule.into());
    e.result = fix.map(Into::into);
    e.lang = Some("pt-BR".into());
    e
}

#[test]
fn list_shows_each_text_once_with_its_count() {
    let s = Store::in_memory().unwrap();
    s.record(&word(Kind::Lookup, "go"), 1).unwrap();
    s.record(&word(Kind::Lookup, "fazer"), 2).unwrap();
    s.record(&word(Kind::Lookup, "Go "), 3).unwrap();
    s.record(&word(Kind::Translation, "go"), 4).unwrap();

    let all = s.list(None, "", 50).unwrap();
    let got: Vec<_> = all
        .iter()
        .map(|h| (h.kind, h.text.as_str(), h.count))
        .collect();
    assert_eq!(
        got,
        [
            (Kind::Translation, "go", 1),
            (Kind::Lookup, "Go", 2),
            (Kind::Lookup, "fazer", 1),
        ]
    );
    assert_eq!(all[1].at, 3);

    let lookups = s.list(Some(Kind::Lookup), "", 50).unwrap();
    assert_eq!(lookups.len(), 2);
    let filtered = s.list(None, "FAZ", 50).unwrap();
    assert_eq!(filtered.len(), 1);
    // `%` e `_` no filtro são texto, não curingas.
    assert!(s.list(None, "%", 50).unwrap().is_empty());
}

#[test]
fn remove_and_clear_by_kind() {
    let s = Store::in_memory().unwrap();
    s.record(&word(Kind::Lookup, "go"), 1).unwrap();
    s.record(&word(Kind::Translation, "go"), 2).unwrap();
    s.record(&correction("concerteza", "spelling", "MORFOLOGIK", None), 3)
        .unwrap();
    assert_eq!(s.remove(Some(Kind::Lookup), "GO").unwrap(), 1);
    assert_eq!(s.list(None, "", 50).unwrap().len(), 2);
    assert_eq!(s.clear(Some(Kind::Correction)).unwrap(), 1);
    assert_eq!(s.count().unwrap(), 1);
    s.clear(None).unwrap();
    assert_eq!(s.count().unwrap(), 0);
}

#[test]
fn empty_text_is_ignored_and_long_text_is_cut() {
    let s = Store::in_memory().unwrap();
    assert_eq!(
        s.record(&NewEvent::new(Kind::Lookup, Origin::Main, "  \n "), 1)
            .unwrap(),
        None
    );
    let long = "palavra ".repeat(100);
    s.record(
        &NewEvent::new(Kind::Translation, Origin::TranslateTab, long),
        2,
    )
    .unwrap();
    let item = &s.list(None, "", 1).unwrap()[0];
    assert!(item.text.ends_with('…'));
    assert!(item.text.chars().count() <= MAX_TEXT_CHARS + 1);
    assert_eq!(item.origin, Origin::TranslateTab);
}

#[test]
fn word_info_fills_pos_and_marks_missing_words() {
    let s = Store::in_memory().unwrap();
    let went = s.record(&word(Kind::Lookup, "went"), 1).unwrap().unwrap();
    let xyz = s.record(&word(Kind::Lookup, "xyzzy"), 2).unwrap().unwrap();
    s.record(
        &NewEvent::new(Kind::Translation, Origin::Popup, "I went home."),
        3,
    )
    .unwrap();
    let missing: Vec<_> = s.words_missing_info(10).unwrap();
    assert_eq!(missing.len(), 2);

    let info = WordInfo {
        lang: Some("en".into()),
        lemma: Some("go".into()),
        pos: Some("verb".into()),
    };
    s.set_word_info(went, &info).unwrap();
    s.set_word_info(xyz, &WordInfo::default()).unwrap();
    assert!(s.words_missing_info(10).unwrap().is_empty());

    let items = s.list(Some(Kind::Lookup), "", 10).unwrap();
    let went_item = items.iter().find(|h| h.text == "went").unwrap();
    assert_eq!(went_item.lemma.as_deref(), Some("go"));
    assert_eq!(went_item.pos.as_deref(), Some("verb"));
    let xyz_item = items.iter().find(|h| h.text == "xyzzy").unwrap();
    assert_eq!(xyz_item.pos, None);
}

#[test]
fn stats_count_words_translations_and_parts_of_speech() {
    let s = Store::in_memory().unwrap();
    let verb = WordInfo {
        lang: Some("en".into()),
        lemma: Some("go".into()),
        pos: Some("verb".into()),
    };
    let noun = WordInfo {
        lang: Some("pt".into()),
        lemma: Some("casa".into()),
        pos: Some("noun".into()),
    };
    for at in 1..=3 {
        let id = s.record(&word(Kind::Lookup, "go"), at).unwrap().unwrap();
        s.set_word_info(id, &verb).unwrap();
    }
    let id = s
        .record(&word(Kind::Translation, "go"), 4)
        .unwrap()
        .unwrap();
    s.set_word_info(id, &verb).unwrap();
    let id = s.record(&word(Kind::Lookup, "casa"), 5).unwrap().unwrap();
    s.set_word_info(id, &noun).unwrap();

    let mut t = NewEvent::new(Kind::Translation, Origin::TranslateTab, "Good morning");
    t.result = Some("Bom dia".into());
    t.lang = Some("en".into());
    t.target_lang = Some("pt".into());
    s.record(&t, 6).unwrap();
    t.result = None;
    s.record(&t, 7).unwrap();

    let st = s.stats(&StatsQuery::default()).unwrap();
    assert_eq!(st.totals.lookups, 4);
    assert_eq!(st.totals.translations, 3);
    assert_eq!(st.totals.distinct_words, 2);
    assert_eq!(st.first_at, Some(1));

    assert_eq!(st.top_words[0].text, "go");
    assert_eq!(st.top_words[0].count, 4);
    assert_eq!(st.top_words[0].lemma.as_deref(), Some("go"));
    assert_eq!(st.top_words[1].text, "casa");

    assert_eq!(st.top_translations[0].text, "Good morning");
    assert_eq!(st.top_translations[0].count, 2);
    assert_eq!(st.top_translations[0].result.as_deref(), Some("Bom dia"));
    assert!(!st.top_translations[0].is_word);

    let pos: Vec<_> = st
        .parts_of_speech
        .iter()
        .map(|p| (p.label.as_str(), p.count))
        .collect();
    assert_eq!(pos, [("verb", 4), ("noun", 1)]);

    // Só a partir do 5: some o "go".
    let recent = s
        .stats(&StatsQuery {
            since: Some(5),
            ..StatsQuery::default()
        })
        .unwrap();
    assert_eq!(recent.top_words.len(), 1);
    assert_eq!(recent.top_words[0].text, "casa");
}

#[test]
fn stats_group_errors_by_category_rule_and_day() {
    let s = Store::in_memory().unwrap();
    // Dia 10 e dia 11 em UTC-3; 02:00 UTC do dia 11 ainda é dia 10 no Brasil.
    let day10 = 10 * DAY + 12 * 3_600_000;
    let late10 = 11 * DAY + 2 * 3_600_000;
    let day11 = 11 * DAY + 15 * 3_600_000;
    s.record(
        &correction("concerteza", "spelling", "MORFOLOGIK", None),
        day10,
    )
    .unwrap();
    s.record(
        &correction("concerteza", "spelling", "MORFOLOGIK", Some("com certeza")),
        late10,
    )
    .unwrap();
    let later = s
        .record(
            &correction("concerteza", "spelling", "MORFOLOGIK", None),
            day11,
        )
        .unwrap()
        .unwrap();
    assert!(s.set_result(later, Some("com certeza")).unwrap());
    assert!(s.set_result(later, None).unwrap());
    s.clear(None).unwrap();
    s.record(
        &correction("concerteza", "spelling", "MORFOLOGIK", None),
        day10,
    )
    .unwrap();
    s.record(
        &correction("concerteza", "spelling", "MORFOLOGIK", Some("com certeza")),
        late10,
    )
    .unwrap();
    s.record(
        &correction("a nível de", "style", "A_NIVEL_DE", None),
        day11,
    )
    .unwrap();
    s.record(
        &correction("Concerteza", "spelling", "MORFOLOGIK", None),
        day11,
    )
    .unwrap();

    let st = s
        .stats(&StatsQuery {
            tz_offset_min: -180,
            ..StatsQuery::default()
        })
        .unwrap();
    assert_eq!(st.totals.corrections, 4);
    assert_eq!(st.totals.accepted_corrections, 1);
    let cats: Vec<_> = st
        .error_categories
        .iter()
        .map(|c| (c.label.as_str(), c.count))
        .collect();
    assert_eq!(cats, [("spelling", 3), ("style", 1)]);

    assert_eq!(st.top_errors[0].text, "Concerteza");
    assert_eq!(st.top_errors[0].count, 3);
    assert_eq!(st.top_errors[0].correction.as_deref(), Some("com certeza"));
    assert_eq!(st.top_errors[0].rule.as_deref(), Some("MORFOLOGIK"));

    let start10 = 10 * DAY + 3 * 3_600_000; // meia-noite em UTC-3
    let start11 = start10 + DAY;
    let trend: Vec<_> = st
        .error_trend
        .iter()
        .map(|p| (p.start, p.category.as_str(), p.count))
        .collect();
    assert_eq!(
        trend,
        [
            (start10, "spelling", 2),
            (start11, "spelling", 1),
            (start11, "style", 1),
        ]
    );

    let weekly = s
        .stats(&StatsQuery {
            tz_offset_min: -180,
            bucket_days: 7,
            ..StatsQuery::default()
        })
        .unwrap();
    assert_eq!(weekly.error_trend.iter().map(|p| p.count).sum::<u64>(), 4);
}

#[test]
fn imports_the_old_history_json_once() {
    let s = Store::in_memory().unwrap();
    let json = r#"[
        {"text":"I went home.","kind":"sentence","origin":"main","at":20},
        {"text":"went","kind":"word","origin":"popup","at":10}
    ]"#;
    assert_eq!(s.import_legacy_json(json).unwrap(), 2);
    let items = s.list(None, "", 10).unwrap();
    assert_eq!(items[0].text, "I went home.");
    assert_eq!(items[0].kind, Kind::Translation);
    assert_eq!(items[0].origin, Origin::Main);
    assert_eq!(items[1].kind, Kind::Lookup);
    assert!(items[1].is_word);
    // Já tem dados: não importa de novo.
    assert_eq!(s.import_legacy_json(json).unwrap(), 0);
    // Arquivo quebrado não derruba nada.
    let fresh = Store::in_memory().unwrap();
    assert_eq!(fresh.import_legacy_json("[{ quebrado").unwrap(), 0);
}

#[test]
fn file_store_round_trips() {
    let dir = std::env::temp_dir().join(format!("history-core-{}", std::process::id()));
    let path = dir.join("history.sqlite");
    {
        let s = Store::open(&path).unwrap();
        s.record(&word(Kind::Lookup, "go"), 1).unwrap();
    }
    let s = Store::open(&path).unwrap();
    assert_eq!(s.count().unwrap(), 1);
    drop(s);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn json_shapes_match_the_interface() {
    let e: NewEvent = serde_json::from_str(
        r#"{"kind":"correction","origin":"checker","text":"concerteza","category":"spelling"}"#,
    )
    .unwrap();
    assert_eq!(e.kind, Kind::Correction);
    assert!(!e.is_word);
    let q: StatsQuery = serde_json::from_str(r#"{"since":5}"#).unwrap();
    assert_eq!(q.limit, 10);
    assert_eq!(q.bucket_days, 1);
}

#[test]
fn errors_are_grouped_with_their_latest_sentence() {
    let s = Store::in_memory().unwrap();
    let mut a = correction("concerteza", "spelling", "MORFOLOGIK", None);
    a.context = Some("Vou concerteza.".into());
    s.record(&a, DAY).unwrap();
    let mut b = correction("concerteza", "spelling", "MORFOLOGIK", Some("com certeza"));
    b.context = Some("Concerteza amanhã.".into());
    s.record(&b, 2 * DAY).unwrap();
    s.record(
        &correction("a nível de", "grammar", "A_NIVEL", None),
        3 * DAY,
    )
    .unwrap();
    let mut en = correction("there", "confused_words", "THEIR", None);
    en.lang = Some("en-US".into());
    s.record(&en, 4 * DAY).unwrap();

    let all = s
        .errors(&ErrorQuery {
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].text, "concerteza");
    assert_eq!(all[0].count, 2);
    assert_eq!(all[0].correction.as_deref(), Some("com certeza"));
    assert_eq!(all[0].context.as_deref(), Some("Concerteza amanhã."));
    assert_eq!(all[0].last_at, 2 * DAY);

    let grammar = s
        .errors(&ErrorQuery {
            category: Some("grammar".into()),
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(grammar.len(), 1);
    let english = s
        .errors(&ErrorQuery {
            lang: Some("EN".into()),
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(english[0].text, "there");
    let recent = s
        .errors(&ErrorQuery {
            since: Some(3 * DAY),
            limit: 10,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(recent.len(), 2);
}

#[test]
fn export_items_group_filter_by_period_and_count() {
    let s = Store::in_memory().unwrap();
    s.record(&word(Kind::Lookup, "go"), DAY).unwrap();
    s.record(&word(Kind::Lookup, "Go"), 2 * DAY).unwrap();
    s.record(&word(Kind::Lookup, "fazer"), 3 * DAY).unwrap();
    s.record(&word(Kind::Lookup, "old"), 10).unwrap();
    let mut t = word(Kind::Translation, "anything");
    t.result = Some("qualquer coisa".into());
    s.record(&t, 4 * DAY).unwrap();
    s.record(&word(Kind::Translation, "anything"), 5 * DAY)
        .unwrap();
    s.record(
        &correction("concerteza", "spelling", "MORFOLOGIK", None),
        DAY,
    )
    .unwrap();
    s.record(
        &correction("concerteza", "spelling", "MORFOLOGIK", Some("com certeza")),
        2 * DAY,
    )
    .unwrap();
    s.record(&correction("concerteza", "grammar", "OUTRA", None), 2 * DAY)
        .unwrap();

    let filter = |kind, since, until, min_count| ExportFilter {
        kind,
        since,
        until,
        min_count,
        limit: 50,
    };
    let lookups = s
        .export_items(&filter(Kind::Lookup, Some(DAY), None, 1))
        .unwrap();
    let got: Vec<_> = lookups.iter().map(|i| (i.text.as_str(), i.count)).collect();
    assert_eq!(got, [("Go", 2), ("fazer", 1)]);

    let frequent = s
        .export_items(&filter(Kind::Lookup, None, None, 2))
        .unwrap();
    assert_eq!(frequent.len(), 1);
    let before = s
        .export_items(&filter(Kind::Lookup, None, Some(2 * DAY), 1))
        .unwrap();
    assert_eq!(before.len(), 2); // "old" e "go" (só a primeira busca)

    // A tradução mais recente não tem resultado; vale a última guardada.
    let tr = s
        .export_items(&filter(Kind::Translation, None, None, 1))
        .unwrap();
    assert_eq!(tr[0].result.as_deref(), Some("qualquer coisa"));
    assert_eq!(tr[0].count, 2);
    assert_eq!(
        s.latest_translation("ANYTHING").unwrap().as_deref(),
        Some("qualquer coisa")
    );
    assert_eq!(s.latest_translation("nada").unwrap(), None);

    let errors = s
        .export_items(&filter(Kind::Correction, None, None, 1))
        .unwrap();
    assert_eq!(errors.len(), 2);
    assert_eq!(errors[0].rule.as_deref(), Some("MORFOLOGIK"));
    assert_eq!(errors[0].result.as_deref(), Some("com certeza"));
    assert_eq!(errors[1].result, None);
}
