//! Testes com o servidor de verdade. Precisam do pacote instalado em
//! `data/languagetool` (`cargo run -p builder --release -- languagetool`) ou
//! de `LANGUAGETOOL_JAR` apontando o `languagetool-server.jar` (ou um
//! classpath como `pasta/*`). Rode com:
//!
//! ```sh
//! cargo test -p grammar-core --release -- --ignored --nocapture
//! ```

use std::path::PathBuf;
use std::time::{Duration, Instant};

use grammar_core::{Category, CheckRequest, Install, Server, find_install};

fn install() -> Install {
    if let Some(jar) = std::env::var_os("LANGUAGETOOL_JAR") {
        return Install {
            root: PathBuf::from("."),
            server_jar: PathBuf::from(jar),
            java: None,
            version: None,
        };
    }
    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    find_install(&[data]).expect("pacote do corretor não instalado em data/languagetool")
}

fn categories(server: &Server, text: &str, lang: Option<&str>) -> Vec<(String, Category)> {
    let start = Instant::now();
    let r = server
        .check(&CheckRequest {
            text: text.into(),
            language: lang.map(String::from),
            preferred_variants: vec!["pt-BR".into(), "en-US".into()],
            mother_tongue: Some("pt-BR".into()),
            ..Default::default()
        })
        .unwrap();
    println!("{} ({}) em {:?}", text, r.language, start.elapsed());
    for i in &r.issues {
        println!(
            "  {:?} {:?} {} → {:?}",
            i.category, i.error, i.rule_id, i.replacements
        );
    }
    r.issues
        .into_iter()
        .map(|i| (i.error, i.category))
        .collect()
}

#[test]
#[ignore = "precisa do LanguageTool instalado"]
fn checks_portuguese_and_english() {
    let server = Server::spawn(&install(), 1024, None).unwrap();
    let start = Instant::now();
    server.wait_ready(Duration::from_secs(90)).unwrap();
    println!("servidor pronto em {:?}", start.elapsed());
    assert!(
        server
            .languages()
            .unwrap()
            .iter()
            .any(|l| l.long_code == "pt-BR")
    );

    let pt = categories(
        &server,
        "Eu fui no mercado ontem , mais não comprei nada. Isso é umm teste.",
        None,
    );
    assert!(pt.contains(&("umm".into(), Category::Spelling)));
    assert!(pt.contains(&("ontem ,".into(), Category::Typography)));
    assert!(pt.contains(&("mais".into(), Category::Grammar)));

    let en = categories(&server, "Their is a apple on the table. I dont know.", None);
    assert!(en.contains(&("Their".into(), Category::ConfusedWords)));
    assert!(en.contains(&("dont".into(), Category::Spelling)));

    let punct = categories(&server, "However I went home.", Some("en-US"));
    assert!(punct.iter().any(|(_, c)| *c == Category::Punctuation));

    let start = Instant::now();
    categories(&server, "Ele vai a escola todos os dias.", Some("pt-BR"));
    assert!(start.elapsed() < Duration::from_secs(2), "checagem lenta");
    server.stop();
    assert!(!server.is_running());
}
