//! Traduz no terminal, mostrando quanto tempo levou.
//!
//! ```sh
//! cargo run -p translate-core --release --example translate -- "I went home after the party."
//! cargo run -p translate-core --release --example translate -- --models data "Eles fizeram tudo."
//! ```
//!
//! Procura `models/opus-mt-en-pt` e `models/opus-mt-pt-en` na pasta de
//! `--models` (padrão: `data`, onde o README manda converter os modelos).

use std::path::PathBuf;
use std::time::Instant;

use dict_core::Language;
use translate_core::{LanguagePair, OpusMt, Translator};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut dir = PathBuf::from("data");
    if let Some(i) = args.iter().position(|a| a == "--models") {
        if i + 1 >= args.len() {
            eprintln!("--models precisa de uma pasta");
            std::process::exit(2);
        }
        dir = PathBuf::from(args.remove(i + 1));
        args.remove(i);
    }
    if args.is_empty() {
        eprintln!("uso: translate [--models <pasta>] \"frase\" [\"outra frase\"...]");
        std::process::exit(2);
    }

    let start = Instant::now();
    let (engine, errors) = OpusMt::open_dirs(std::slice::from_ref(&dir));
    for e in &errors {
        eprintln!("erro: {e}");
    }
    if engine.models().is_empty() {
        eprintln!(
            "nenhum modelo em {}; veja a seção \"Tradutor (fase 5)\" do README",
            dir.join(translate_core::MODELS_DIR).display()
        );
        std::process::exit(1);
    }
    for m in engine.models() {
        let i = m.info();
        println!(
            "modelo {}→{} ({} ms para abrir{})",
            i.source.code(),
            i.target.code(),
            i.load_ms,
            i.prefix
                .map(|p| format!(", prefixo {p}"))
                .unwrap_or_default()
        );
    }
    println!("abertura total: {} ms\n", start.elapsed().as_millis());

    for text in &args {
        let pair = LanguagePair::for_text(text, Language::Pt, Language::En);
        let start = Instant::now();
        match engine.translate(text, pair) {
            Ok(t) => println!(
                "[{}→{}, {} ms] {text}\n  → {t}\n",
                pair.source.code(),
                pair.target.code(),
                start.elapsed().as_millis()
            ),
            Err(e) => println!(
                "[{}→{}] {text}\n  erro: {e}\n",
                pair.source.code(),
                pair.target.code()
            ),
        }
    }
}
