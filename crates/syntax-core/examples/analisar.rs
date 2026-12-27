//! Baixa o modelo (se faltar) e analisa as frases da entrada padrão, uma por
//! linha, sem abrir o app:
//!
//! ```sh
//! echo "O menino comprou um livro." |
//!   cargo run --release -p syntax-core --example analisar -- pt /tmp/raio-x
//! ```

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use syntax_core::{Lang, analyze, install, net::Network, school};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [lang, dir] = args.as_slice() else {
        return Err("uso: analisar <pt|en> <pasta dos modelos>".into());
    };
    let lang = Lang::from_code(lang).ok_or("idioma desconhecido")?;
    let dir = PathBuf::from(dir);
    let dirs = [dir.clone()];
    if install::find(&dirs, lang).is_none() {
        let total = install::download_size(lang) / 1_000_000;
        let mut shown = 0;
        install::install(
            &dir,
            lang,
            &mut |done| {
                let mb = done / 1_000_000;
                if mb >= shown + 100 {
                    shown = mb;
                    eprintln!("{mb} de {total} MB");
                }
            },
            &AtomicBool::new(false),
        )?;
    }
    let files = install::find(&dirs, lang).ok_or("o modelo não ficou instalado")?;
    let network = Network::open(&files.model, &files.pieces)?;

    for line in std::io::stdin().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let sentence = school::explain(&line, &analyze(&network, &line, lang)?, lang);
        println!("{line}");
        for word in &sentence.words {
            let doubt = if word.class_doubt || word.function_doubt.is_some() {
                " (?)"
            } else {
                ""
            };
            println!(
                "  {:<16} {:<36} {}{doubt}",
                word.form, word.class_name, word.function_name
            );
        }
        println!();
    }
    Ok(())
}
