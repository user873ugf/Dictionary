//! `builder`: gera os pacotes de dados do dicionário.
//!
//! Fase 0: só lista os pacotes previstos. Na fase 2 ganha os comandos que
//! baixam os dumps do kaikki.org e geram `en.sqlite` e `pt.sqlite`.
//!
//! Uso: `cargo run -p builder -- list`

use dict_core::DictionaryPack;
use std::process::ExitCode;

fn usage() -> &'static str {
    "builder: gera os pacotes de dados do dicionário\n\n\
     Comandos:\n  \
     list    lista os pacotes previstos para a v0.1\n  \
     help    mostra esta ajuda"
}

fn pack_lines() -> Vec<String> {
    DictionaryPack::DEFAULT
        .iter()
        .map(|p| {
            let kind = if p.is_monolingual() {
                "monolíngue"
            } else {
                "bilíngue"
            };
            format!("{:<14} {}", p.file_name(), kind)
        })
        .collect()
}

fn main() -> ExitCode {
    let cmd = std::env::args().nth(1);
    match cmd.as_deref() {
        Some("list") => {
            for line in pack_lines() {
                println!("{line}");
            }
            ExitCode::SUCCESS
        }
        None | Some("help" | "-h" | "--help") => {
            println!("{}", usage());
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("comando desconhecido: {other}\n\n{}", usage());
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_every_default_pack() {
        let lines = pack_lines();
        assert_eq!(lines.len(), DictionaryPack::DEFAULT.len());
        assert!(
            lines
                .iter()
                .any(|l| l.starts_with("en-pt.sqlite") && l.ends_with("bilíngue"))
        );
    }
}
