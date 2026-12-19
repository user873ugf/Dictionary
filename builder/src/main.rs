//! `builder`: gera os pacotes de dados do dicionário.
//!
//! ```text
//! cargo run -p builder --release -- build all
//! cargo run -p builder --release -- validate all
//! cargo run -p builder --release -- models
//! cargo run -p builder --release -- languagetool
//! ```

use anyhow::{Context, Result, bail};
use builder::bilingual::{self, Corpus};
use builder::corpus;
use builder::pack::{self, SourceInfo};
use builder::sources::{self, human_bytes};
use builder::{default_data_dir, validate};
use dict_core::{Bilingual, DictionaryPack, Language, Library, WordIndex};
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

fn usage() -> String {
    format!(
        "builder: gera os pacotes de dados do dicionário\n\n\
         Uso: builder <comando> [en|pt|en-pt|all] [opções]\n       \
         builder lookup|complete|search <texto>... [opções]\n       \
         builder models [--python <python>] [--force]\n       \
         builder languagetool [--no-java]\n\n\
         Comandos:\n  \
         list        lista os pacotes previstos para a v0.1\n  \
         download    baixa os dumps (kaikki.org, Tatoeba, OPUS) para <dados>/downloads\n  \
         build       baixa (se faltar) e gera <dados>/<idioma>.sqlite; en-pt gera o\n              \
         bilíngue a partir de en.sqlite, pt.sqlite e dos corpora\n  \
         upgrade     acrescenta a um pacote já gerado a conjugação completa dos\n              \
         verbos e, no inglês, os sinônimos do WordNet (sem gerar tudo de novo)\n  \
         validate    confere um pacote gerado com palavras conhecidas\n  \
         lookup      consulta palavras nos pacotes gerados e mostra o tempo\n  \
         complete    autocompletar: palavras que começam com o texto\n  \
         search      busca de texto completo nas definições e exemplos\n  \
         models      baixa os modelos de tradução OPUS-MT e converte para int8 em\n              \
         <dados>/models (precisa do Python 3)\n  \
         languagetool  baixa o corretor (LanguageTool e um Java próprio) para\n              \
         <dados>/languagetool\n  \
         help        mostra esta ajuda\n\n\
         Opções:\n  \
         --data-dir <pasta>   pasta dos dados (padrão: {})\n  \
         --input <arquivo>    gera a partir deste JSONL (.jsonl ou .jsonl.gz) sem baixar\n  \
         --force              baixa de novo mesmo se o dump já existir\n  \
         --no-opus            en-pt só com o Tatoeba (sem baixar o OpenSubtitles do OPUS)\n  \
         --python <python>    Python usado por `models` (padrão: python, python3 ou py)\n  \
         --no-java            languagetool sem baixar o Java (usa o do sistema)",
        default_data_dir().display()
    )
}

struct Args {
    command: String,
    /// Textos de `lookup`, `complete` e `search`.
    words: Vec<String>,
    langs: Vec<Language>,
    /// Inclui o pacote bilíngue `en-pt`.
    bilingual: bool,
    data_dir: PathBuf,
    no_opus: bool,
    input: Option<PathBuf>,
    force: bool,
    python: Option<String>,
    /// `languagetool` sem baixar o Java.
    no_java: bool,
}

fn parse_args() -> Result<Args> {
    let mut it = std::env::args().skip(1);
    let command = it.next().unwrap_or_else(|| "help".into());
    let mut langs = None;
    let mut data_dir = default_data_dir();
    let mut input = None;
    let mut force = false;
    let mut no_opus = false;
    let mut python = None;
    let mut no_java = false;
    let mut bilingual = None;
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
            "--no-opus" => no_opus = true,
            "--no-java" => no_java = true,
            "--python" => python = Some(it.next().context("--python precisa de um executável")?),
            _ if takes_words => words.push(a),
            "all" => {
                langs = Some(Language::ALL.to_vec());
                bilingual = Some(true);
            }
            "en-pt" => {
                langs = Some(Vec::new());
                bilingual = Some(true);
            }
            other => match Language::from_code(other) {
                Some(l) => {
                    langs = Some(vec![l]);
                    bilingual = Some(false);
                }
                None => bail!("argumento desconhecido: {other}"),
            },
        }
    }
    let langs = langs.unwrap_or_else(|| Language::ALL.to_vec());
    let bilingual = bilingual.unwrap_or(true);
    if input.is_some() && (langs.len() != 1 || bilingual) {
        bail!("--input precisa de um idioma só (en ou pt)");
    }
    if takes_words && words.is_empty() {
        bail!("{command} precisa de pelo menos um texto");
    }
    Ok(Args {
        command,
        words,
        langs,
        bilingual,
        data_dir,
        input,
        force,
        no_opus,
        python,
        no_java,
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
    if lang == Language::En
        && let Err(e) = add_wordnet(args, &out)
    {
        println!("  aviso: sem os sinônimos do WordNet ({e:#}); rode `upgrade en` depois");
    }
    let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
    println!(
        "  pronto: {} verbetes, {} acepções, {} exemplos, {} flexões, {} formas verbais, {} pronúncias, {} traduções, {} sinônimos/antônimos",
        s.entries,
        s.senses,
        s.examples,
        s.forms,
        s.verb_forms,
        s.pronunciations,
        s.translations,
        s.relations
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

/// Baixa o Open English WordNet (se faltar) e grava os sinônimos por
/// sentido no pacote inglês.
fn add_wordnet(args: &Args, pack: &Path) -> Result<()> {
    let t = Instant::now();
    println!("  sinônimos do Open English WordNet:");
    let d = builder::wordnet::download(&args.data_dir.join("downloads"), args.force)?;
    let thesaurus = builder::wordnet::parse_file(&d.path)?;
    let mut conn = Connection::open(pack)?;
    let n = builder::wordnet::write(&mut conn, &thesaurus)?;
    println!(
        "  {n} grupos de sinônimos para {} palavras em {:.1} s",
        thesaurus.words.len(),
        t.elapsed().as_secs_f64()
    );
    Ok(())
}

/// `upgrade`: acrescenta a conjugação completa (e, no inglês, o WordNet) a
/// um pacote já gerado, relendo o dump baixado.
fn upgrade(args: &Args, lang: Language) -> Result<bool> {
    let start = Instant::now();
    println!("== {} ({}) ==", lang.name_pt(), lang.code());
    let out = pack_path(&args.data_dir, lang);
    if !out.is_file() {
        bail!(
            "{} não existe; gere com `cargo run -p builder --release -- build {}`",
            out.display(),
            lang.code()
        );
    }
    let input = match &args.input {
        Some(p) => p.clone(),
        None => sources::download(&args.data_dir.join("downloads"), lang, args.force)?.path,
    };
    println!("  lendo os verbos de {}...", input.display());
    let mut conn = Connection::open(&out)?;
    let n = pack::upgrade_verb_forms(&mut conn, pack::open_jsonl(&input)?, lang)?;
    println!("  {n} formas verbais gravadas");
    drop(conn);
    if lang == Language::En {
        add_wordnet(args, &out)?;
    }
    println!(
        "  {} atualizado em {:.0} s",
        out.display(),
        start.elapsed().as_secs_f64()
    );
    Ok(true)
}

fn bilingual_path(data_dir: &Path) -> PathBuf {
    data_dir.join(DictionaryPack::bilingual(Language::En, Language::Pt).file_name())
}

/// Baixa os corpora que faltam e devolve a lista na ordem de leitura.
fn download_corpora(args: &Args) -> Result<Vec<Corpus>> {
    let downloads = args.data_dir.join("downloads");
    println!("  Tatoeba:");
    let (tatoeba, _) = corpus::download_tatoeba(&downloads, args.force)?;
    let mut list = vec![Corpus::Tatoeba(tatoeba)];
    if !args.no_opus {
        println!("  OPUS (OpenSubtitles en-pt):");
        let opus = corpus::download_opus(&downloads, args.force)?;
        list.push(Corpus::Moses {
            name: "OpenSubtitles".into(),
            zip: opus.path,
        });
    }
    Ok(list)
}

fn build_bilingual(args: &Args) -> Result<bool> {
    let start = Instant::now();
    println!("== Inglês → Português (en-pt) ==");
    let en = pack_path(&args.data_dir, Language::En);
    if !en.is_file() {
        bail!(
            "{} não existe; gere antes com `cargo run -p builder --release -- build en`",
            en.display()
        );
    }
    let pt = Some(pack_path(&args.data_dir, Language::Pt)).filter(|p| p.is_file());
    if pt.is_none() {
        println!(
            "  aviso: sem pt.sqlite, faltam as traduções da edição portuguesa e as flexões portuguesas"
        );
    }
    let corpora = download_corpora(args)?;
    let out = bilingual_path(&args.data_dir);
    println!("  gerando {}...", out.display());
    let s = bilingual::build(&bilingual::Inputs { en, pt, corpora }, &out)?;
    let size = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
    println!(
        "  pronto: {} verbetes, {} traduções ({} da edição portuguesa, {} vistas nos corpora), {} exemplos, {} flexões",
        s.entries, s.translations, s.reverse_translations, s.attested, s.examples, s.forms
    );
    println!(
        "  {} com {} em {:.0} s",
        out.display(),
        human_bytes(size),
        start.elapsed().as_secs_f64()
    );
    validate_bilingual(&out, !args.no_opus)
}

fn validate_bilingual(path: &Path, full: bool) -> Result<bool> {
    if !path.is_file() {
        bail!(
            "{} não existe; gere com `cargo run -p builder --release -- build en-pt`",
            path.display()
        );
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    print_outcomes(path, &bilingual::validate(&conn, full)?)
}

fn print_outcomes(path: &Path, results: &[validate::Outcome]) -> Result<bool> {
    let failed = results.iter().filter(|r| !r.ok).count();
    println!("  validação de {}:", path.display());
    for r in results {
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

fn validate_pack(path: &Path, lang: Language, full: bool) -> Result<bool> {
    if !path.is_file() {
        bail!(
            "{} não existe; gere com `cargo run -p builder --release -- build {}`",
            path.display(),
            lang.code()
        );
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    print_outcomes(path, &validate::run(&conn, lang, full)?)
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
    let bi = if args.command == "lookup" {
        let (mut found, errors) = Bilingual::open_dirs(std::slice::from_ref(&args.data_dir));
        for (path, e) in errors {
            eprintln!("  {}: {e}", path.display());
        }
        found.pop()
    } else {
        None
    };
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
                if let Some(b) = &bi {
                    let t = Instant::now();
                    let r = b.lookup(word)?;
                    println!("\"{word}\" em en-pt → {}", ms(t));
                    for e in &r.entries {
                        let list: Vec<String> = e
                            .translations
                            .iter()
                            .take(8)
                            .map(|t| format!("{} ({})", t.word, t.freq))
                            .collect();
                        println!("  [en-pt] {} ({}): {}", e.word, e.pos, list.join(", "));
                        for t in e.translations.iter().take(3) {
                            if let Some(x) = t.examples.first() {
                                println!(
                                    "      {} → {}",
                                    x.text,
                                    x.translation.as_deref().unwrap_or("")
                                );
                            }
                        }
                    }
                }
                let t = Instant::now();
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
            if args.bilingual {
                println!("== Corpora paralelos (en-pt) ==");
                download_corpora(args)?;
            }
            Ok(true)
        }
        "build" => {
            let mut ok = true;
            for &lang in &args.langs {
                ok &= build(args, lang)?;
            }
            if args.bilingual {
                ok &= build_bilingual(args)?;
            }
            Ok(ok)
        }
        "upgrade" => {
            let mut ok = true;
            for &lang in &args.langs {
                ok &= upgrade(args, lang)?;
            }
            Ok(ok)
        }
        "validate" => {
            let mut ok = true;
            for &lang in &args.langs {
                ok &= validate_pack(&pack_path(&args.data_dir, lang), lang, true)?;
            }
            if args.bilingual {
                ok &= validate_bilingual(&bilingual_path(&args.data_dir), true)?;
            }
            Ok(ok)
        }
        "lookup" | "complete" | "search" => search(args),
        "models" => {
            builder::models::convert_all(&args.data_dir, args.python.as_deref(), args.force)?;
            Ok(true)
        }
        "languagetool" => {
            install_languagetool(args)?;
            Ok(true)
        }
        "help" | "-h" | "--help" => {
            println!("{}", usage());
            Ok(true)
        }
        other => bail!("comando desconhecido: {other}\n\n{}", usage()),
    }
}

fn install_languagetool(args: &Args) -> Result<()> {
    use grammar_core::install::{self, InstallOptions, Step};
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut last: Option<(Step, u64)> = None;
    let mut progress = |p: grammar_core::Progress| {
        // Uma linha por etapa e a cada 25 MB.
        let mb = p.done >> 20;
        let print = match last {
            Some((step, prev)) => step != p.step || mb >= prev + 25,
            None => true,
        };
        if print {
            last = Some((p.step, mb));
            let label = match p.step {
                Step::DownloadJava => "baixando o Java",
                Step::DownloadLanguageTool => "baixando o LanguageTool",
                Step::Extract => "extraindo",
                Step::Done => "pronto",
            };
            match p.total {
                Some(t) if p.step != Step::Extract => {
                    println!("  {label}: {} de {}", human_bytes(p.done), human_bytes(t))
                }
                _ if p.done > 0 => println!("  {label}: {}", human_bytes(p.done)),
                _ => println!("  {label}"),
            }
        }
    };
    println!(
        "== Corretor: LanguageTool {} em {} ==",
        install::LT_VERSION,
        args.data_dir.join(install::DIR_NAME).display()
    );
    let options = InstallOptions {
        with_java: !args.no_java,
    };
    let found = install::install(&args.data_dir, options, &mut progress, &cancel)
        .map_err(anyhow::Error::msg)?;
    println!("  servidor: {}", found.server_jar.display());
    match &found.java {
        Some(java) => println!("  java: {}", java.display()),
        None => println!("  java: o do sistema (JAVA_HOME ou PATH)"),
    }
    Ok(())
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
