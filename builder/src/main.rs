//! `builder`: gera os pacotes de dados do dicionário.
//!
//! ```text
//! cargo run -p builder --release -- build all
//! cargo run -p builder --release -- validate all
//! ```

use anyhow::{Context, Result, bail};
use builder::pack::{self, SourceInfo};
use builder::sources::{self, human_bytes};
use builder::{default_data_dir, validate};
use dict_core::{DictionaryPack, Language, Library, WordIndex};
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

fn usage() -> String {
    format!(
        "builder: gera os pacotes de dados do dicionário\n\n\
         Uso: builder <comando> [en|pt|all] [opções]\n       \
         builder lookup|complete|search <texto>... [opções]\n\n\
         Comandos:\n  \
         list        lista os pacotes previstos para a v0.1\n  \
         download    baixa os dumps do kaikki.org para <dados>/downloads\n  \
         build       baixa (se faltar) e gera <dados>/<idioma>.sqlite\n  \
         validate    confere um pacote gerado com palavras conhecidas\n  \
         lookup      consulta palavras nos pacotes gerados e mostra o tempo\n  \
         complete    autocompletar: palavras que começam com o texto\n  \
         search      busca de texto completo nas definições e exemplos\n  \
         help        mostra esta ajuda\n\n\
         Opções:\n  \
         --data-dir <pasta>   pasta dos dados (padrão: {})\n  \
         --input <arquivo>    gera a partir deste JSONL (.jsonl ou .jsonl.gz) sem baixar\n  \
         --force              baixa de novo mesmo se o dump já existir",
        default_data_dir().display()
    )
}

struct Args {
    command: String,
    /// Textos de `lookup`, `complete` e `search`.
    words: Vec<String>,
    langs: Vec<Language>,
    data_dir: PathBuf,
    input: Option<PathBuf>,
    force: bool,
}

fn parse_args() -> Result<Args> {
    let mut it = std::env::args().skip(1);
    let command = it.next().unwrap_or_else(|| "help".into());
    let mut langs = None;
    let mut data_dir = default_data_dir();
    let mut input = None;
    let mut force = false;
    let mut words = Vec::new();
    let takes_words = matches!(command.as_str(), "lookup" | "complete" | "search");
    while let Some(a) = it.next() {
        match a.as_str() {
            "--data-dir" => data_dir = it.next().context("--data-dir precisa de uma pasta")?.into(),
            "--input" => {
                input = Some(PathBuf::from(
                    it.next().context("--input precisa de um arquivo")?,
                ))
            }
            "--force" => force = true,
            _ if takes_words => words.push(a),
            "all" => langs = Some(Language::ALL.to_vec()),
            other => match Language::from_code(other) {
                Some(l) => langs = Some(vec![l]),
                None => bail!("argumento desconhecido: {other}"),
            },
        }
    }
    let langs = langs.unwrap_or_else(|| Language::ALL.to_vec());
    if input.is_some() && langs.len() != 1 {
        bail!("--input precisa de um idioma só (en ou pt)");
    }
    if takes_words && words.is_empty() {
        bail!("{command} precisa de pelo menos um texto");
    }
    Ok(Args {
        command,
        words,
        langs,
        data_dir,
        input,
        force,
    })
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

fn pack_path(data_dir: &Path, lang: Language) -> PathBuf {
    data_dir.join(DictionaryPack::mono(lang).file_name())
}

fn build(args: &Args, lang: Language) -> Result<bool> {
    let start = Instant::now();
    println!("== {} ({}) ==", lang.name_pt(), lang.code());
    let (input, source) = match &args.input {
        Some(p) => (
            p.clone(),
            SourceInfo {
                url: p.display().to_string(),
                last_modified: None,
            },
        ),
        None => {
            let d = sources::download(&args.data_dir.join("downloads"), lang, args.force)?;
            (
                d.path,
                SourceInfo {
                    url: d.url,
                    last_modified: d.last_modified,
                },
            )
        }
    };
    let out = pack_path(&args.data_dir, lang);
    println!("  gerando {}...", out.display());
    let s = pack::build(&input, &out, lang, &source)?;
    let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
    println!(
        "  pronto: {} verbetes, {} acepções, {} exemplos, {} flexões, {} pronúncias, {} traduções, {} sinônimos/antônimos",
        s.entries, s.senses, s.examples, s.forms, s.pronunciations, s.translations, s.relations
    );
    if s.bad_lines > 0 {
        println!("  {} linhas ilegíveis foram puladas", s.bad_lines);
    }
    println!(
        "  {} com {} em {:.0} s",
        out.display(),
        human_bytes(size),
        start.elapsed().as_secs_f64()
    );
    let t = Instant::now();
    let conn = Connection::open_with_flags(&out, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    WordIndex::build(&conn)?.save(&out)?;
    println!(
        "  índice de palavras (fst) gerado em {:.1} s",
        t.elapsed().as_secs_f64()
    );
    // Com --input (amostra) não exige o mínimo de verbetes.
    validate_pack(&out, lang, args.input.is_none())
}

fn validate_pack(path: &Path, lang: Language, full: bool) -> Result<bool> {
    if !path.is_file() {
        bail!(
            "{} não existe; gere com `cargo run -p builder --release -- build {}`",
            path.display(),
            lang.code()
        );
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let results = validate::run(&conn, lang, full)?;
    let failed = results.iter().filter(|r| !r.ok).count();
    println!("  validação de {}:", path.display());
    for r in &results {
        println!(
            "    [{}] {}",
            if r.ok { "ok" } else { "FALHOU" },
            r.description
        );
    }
    if failed == 0 {
        println!("  tudo certo ({} checagens)", results.len());
    } else {
        println!("  {failed} de {} checagens falharam", results.len());
    }
    Ok(failed == 0)
}

/// Abre os pacotes de `data/` para os comandos de busca.
fn open_library(args: &Args) -> Result<Library> {
    let t = Instant::now();
    let (lib, errors) = Library::open_dirs(std::slice::from_ref(&args.data_dir));
    for e in &errors {
        eprintln!("  {}: {}", e.path.display(), e.message);
    }
    if lib.dictionaries().is_empty() {
        bail!(
            "nenhum pacote em {}; gere com `cargo run -p builder --release -- build all`",
            args.data_dir.display()
        );
    }
    let names: Vec<String> = lib
        .dictionaries()
        .iter()
        .map(|d| format!("{} ({} palavras)", d.language().code(), d.index().len()))
        .collect();
    println!(
        "pacotes abertos em {:.1} s: {}",
        t.elapsed().as_secs_f64(),
        names.join(", ")
    );
    Ok(lib)
}

fn ms(t: Instant) -> String {
    format!("{:.2} ms", t.elapsed().as_secs_f64() * 1000.0)
}

/// `lookup`, `complete` e `search`: mostram o resultado resumido e o tempo.
fn search(args: &Args) -> Result<bool> {
    let lib = open_library(args)?;
    let mut ok = true;
    for word in &args.words {
        println!();
        let t = Instant::now();
        match args.command.as_str() {
            "complete" => {
                let found = lib.complete(word, 10);
                println!("\"{word}\" → {} ({})", ms(t), found.len());
                for c in found {
                    println!("  {} [{}]", c.word, c.language.code());
                }
            }
            "search" => {
                for d in lib.dictionaries() {
                    let t = Instant::now();
                    let hits = d.search_text(word, 10)?;
                    println!("\"{word}\" em {} → {}", d.language().code(), ms(t));
                    for h in hits {
                        println!("  {} ({}): {}", h.word, h.pos, h.gloss);
                    }
                }
            }
            _ => {
                let results = lib.lookup(word)?;
                println!("\"{word}\" → {}", ms(t));
                ok &= results.iter().any(|r| !r.is_empty());
                for r in results {
                    let lang = r.language.code();
                    if r.is_empty() {
                        let s: Vec<&str> = r.suggestions.iter().map(|s| s.word.as_str()).collect();
                        println!("  [{lang}] nada encontrado; sugestões: {}", s.join(", "));
                        continue;
                    }
                    if let Some(c) = &r.corrected {
                        println!("  [{lang}] mostrando \"{c}\"");
                    }
                    for inf in &r.inflections {
                        println!(
                            "  [{lang}] flexão: {} → {} ({}) {}",
                            inf.form,
                            inf.lemma,
                            inf.pos,
                            inf.tags.join(", ")
                        );
                    }
                    for e in &r.entries {
                        let first = e.senses.first().map(|s| s.gloss.as_str()).unwrap_or("");
                        println!(
                            "  [{lang}] {} ({}, {} acepções{}): {first}",
                            e.word,
                            e.pos,
                            e.senses.len(),
                            if e.is_form_of { ", remissão" } else { "" }
                        );
                    }
                }
            }
        }
    }
    Ok(ok)
}

fn run(args: &Args) -> Result<bool> {
    match args.command.as_str() {
        "list" => {
            for line in pack_lines() {
                println!("{line}");
            }
            Ok(true)
        }
        "download" => {
            for &lang in &args.langs {
                println!("== {} ({}) ==", lang.name_pt(), lang.code());
                sources::download(&args.data_dir.join("downloads"), lang, args.force)?;
            }
            Ok(true)
        }
        "build" => {
            let mut ok = true;
            for &lang in &args.langs {
                ok &= build(args, lang)?;
            }
            Ok(ok)
        }
        "validate" => {
            let mut ok = true;
            for &lang in &args.langs {
                ok &= validate_pack(&pack_path(&args.data_dir, lang), lang, true)?;
            }
            Ok(ok)
        }
        "lookup" | "complete" | "search" => search(args),
        "help" | "-h" | "--help" => {
            println!("{}", usage());
            Ok(true)
        }
        other => bail!("comando desconhecido: {other}\n\n{}", usage()),
    }
}

fn main() -> ExitCode {
    let result = parse_args().and_then(|a| run(&a));
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("erro: {e:#}");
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
