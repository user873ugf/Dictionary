//! Testes com os modelos de verdade, em `data/models` na raiz do
//! repositório (ou na pasta de `DICIONARIO_DATA_DIR`). Ficam fora do
//! `cargo test` normal porque os modelos não entram no Git:
//!
//! ```sh
//! cargo test -p translate-core --release -- --ignored
//! ```

use std::path::PathBuf;
use std::time::{Duration, Instant};

use dict_core::Language::{En, Pt};
use translate_core::{LanguagePair, OpusMt, Translator};

/// Meta do plano: frase curta traduzida em até 2 s na CPU.
const LIMIT: Duration = Duration::from_secs(2);

fn engine() -> OpusMt {
    let dir = std::env::var_os("DICIONARIO_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"));
    let (engine, errors) = OpusMt::open_dirs(std::slice::from_ref(&dir));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(
        engine.models().len(),
        2,
        "faltam modelos em {}",
        dir.join("models").display()
    );
    engine
}

fn timed(engine: &OpusMt, text: &str, pair: LanguagePair) -> String {
    let start = Instant::now();
    let out = engine.translate(text, pair).unwrap();
    let elapsed = start.elapsed();
    println!("[{elapsed:?}] {text} → {out}");
    assert!(elapsed <= LIMIT, "levou {elapsed:?}: {text}");
    out
}

// Um teste só: vários em paralelo disputariam a CPU e o tempo medido
// deixaria de ser o de uma tradução.
#[test]
#[ignore = "precisa dos modelos em data/models"]
fn translates_offline_within_two_seconds() {
    let e = engine();
    let en_pt = LanguagePair::new(En, Pt);

    let out = timed(&e, "I went home after the party.", en_pt);
    assert!(out.contains("casa") && out.contains("festa"), "{out}");
    // Português do Brasil.
    let out = timed(&e, "Could you send me your cell phone number?", en_pt);
    assert!(out.contains("celular"), "{out}");

    let out = timed(&e, "Eles fizeram tudo o que podiam.", en_pt.reversed());
    assert!(out.contains("everything"), "{out}");

    // Parágrafos continuam separados.
    let out = timed(
        &e,
        "The bus was late. We walked home.\n\nIt rained all night.",
        en_pt,
    );
    assert_eq!(out.matches("\n\n").count(), 1, "{out}");
    assert!(out.split("\n\n").all(|p| !p.trim().is_empty()), "{out}");
}
