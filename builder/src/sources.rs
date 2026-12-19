//! De onde vêm os dumps e como baixá-los.

use anyhow::{Context, Result, bail};
use dict_core::Language;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Um arquivo JSONL (comprimido com gzip) do kaikki.org.
#[derive(Debug, Clone, Copy)]
pub struct Source {
    pub url: &'static str,
    /// Tamanho aproximado do download, para avisar o usuário.
    pub approx_mb: u32,
    /// O dump bruto da edição traz todos os idiomas; o `builder` filtra.
    pub whole_edition: bool,
}

/// Fontes de cada idioma, na ordem de preferência. Se a primeira sumir
/// (o kaikki avisa que os arquivos por idioma vão ser removidos), o
/// download passa para a seguinte.
pub fn sources(lang: Language) -> &'static [Source] {
    match lang {
        Language::En => &[
            // Só o inglês, da edição inglesa do Wiktionary.
            Source {
                url: "https://kaikki.org/dictionary/English/kaikki.org-dictionary-English.jsonl.gz",
                approx_mb: 535,
                whole_edition: false,
            },
            // Edição inglesa inteira (todos os idiomas): bem maior.
            Source {
                url: "https://kaikki.org/dictionary/raw-wiktextract-data.jsonl.gz",
                approx_mb: 3100,
                whole_edition: true,
            },
        ],
        Language::Pt => &[
            // Edição portuguesa inteira: pequena, o filtro tira os outros idiomas.
            Source {
                url: "https://kaikki.org/ptwiktionary/raw-wiktextract-data.jsonl.gz",
                approx_mb: 38,
                whole_edition: true,
            },
        ],
    }
}

/// Um dump já baixado.
#[derive(Debug, Clone)]
pub struct Downloaded {
    pub path: PathBuf,
    pub url: String,
    /// Cabeçalho `Last-Modified` do servidor, gravado no `meta` do pacote.
    pub last_modified: Option<String>,
}

pub fn dump_path(downloads: &Path, lang: Language) -> PathBuf {
    downloads.join(format!("{}-kaikki.jsonl.gz", lang.code()))
}

fn info_path(dump: &Path) -> PathBuf {
    with_suffix(dump, ".source")
}

/// Dump que já está no disco, se houver.
pub fn existing(downloads: &Path, lang: Language) -> Option<Downloaded> {
    existing_at(&dump_path(downloads, lang))
}

/// Arquivo baixado que já está em `path`, com a URL de onde veio.
pub fn existing_at(path: &Path) -> Option<Downloaded> {
    if !path.is_file() {
        return None;
    }
    let info = fs::read_to_string(info_path(path)).unwrap_or_default();
    let mut lines = info.lines();
    let url = lines.next().unwrap_or("desconhecida").to_string();
    let last_modified = lines.next().map(str::to_string).filter(|s| !s.is_empty());
    Some(Downloaded {
        path: path.to_path_buf(),
        url,
        last_modified,
    })
}

fn agent() -> ureq::Agent {
    // ring como provedor do rustls: compila no Windows sem NASM/CMake
    // (o padrão, aws-lc-rs, exige). A falta de criptografia pós-quântica,
    // motivo do aviso de obsoleto, não importa para baixar dados públicos.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    ureq::Agent::config_builder()
        .user_agent(concat!("dicionario-builder/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
}

/// Baixa o dump de um idioma para `downloads`. Se o arquivo já existe com o
/// mesmo tamanho do servidor, não baixa de novo (a não ser com `force`).
pub fn download(downloads: &Path, lang: Language, force: bool) -> Result<Downloaded> {
    download_from(downloads, lang, sources(lang), force)
}

/// Como [`download`], com a lista de fontes explícita (usada nos testes).
pub fn download_from(
    downloads: &Path,
    lang: Language,
    list: &[Source],
    force: bool,
) -> Result<Downloaded> {
    fs::create_dir_all(downloads)
        .with_context(|| format!("não consegui criar {}", downloads.display()))?;
    let path = dump_path(downloads, lang);
    let agent = agent();
    let mut last_err = None;
    for source in list {
        match fetch_with(&agent, &path, source.url, Some(source.approx_mb), force)? {
            Fetched::Done(d) => return Ok(d),
            Fetched::Gone(e) => {
                eprintln!("  {e}; tentando a próxima fonte");
                last_err = Some(e);
            }
        }
    }
    Err(last_err.unwrap_or_else(|| anyhow::anyhow!("nenhuma fonte para {}", lang.code())))
}

/// Baixa `url` para `<downloads>/<file_name>`, com as mesmas regras de
/// [`download`] (não baixa de novo se o tamanho bater).
pub fn fetch(downloads: &Path, file_name: &str, url: &str, force: bool) -> Result<Downloaded> {
    fs::create_dir_all(downloads)
        .with_context(|| format!("não consegui criar {}", downloads.display()))?;
    match fetch_with(&agent(), &downloads.join(file_name), url, None, force)? {
        Fetched::Done(d) => Ok(d),
        Fetched::Gone(e) => Err(e),
    }
}

enum Fetched {
    Done(Downloaded),
    /// O servidor diz que o arquivo não existe (404/410).
    Gone(anyhow::Error),
}

fn fetch_with(
    agent: &ureq::Agent,
    path: &Path,
    url: &str,
    approx_mb: Option<u32>,
    force: bool,
) -> Result<Fetched> {
    let head = match agent.head(url).call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(code)) if code == 404 || code == 410 => {
            return Ok(Fetched::Gone(anyhow::anyhow!(
                "{url} não existe mais (HTTP {code})"
            )));
        }
        Err(e) => return Err(e).with_context(|| format!("falha ao consultar {url}")),
    };
    let header = |name: &str| {
        head.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let remote_len: Option<u64> = header("content-length").and_then(|v| v.parse().ok());
    let last_modified = header("last-modified");

    let local_len = fs::metadata(path).map(|m| m.len()).ok();
    let same_source = existing_at(path).is_some_and(|d| d.url == url);
    if !force && same_source && local_len.is_some() && local_len == remote_len {
        println!(
            "  {} já baixado ({})",
            path.display(),
            human_bytes(local_len.unwrap_or(0))
        );
        return Ok(Fetched::Done(Downloaded {
            path: path.to_path_buf(),
            url: url.to_string(),
            last_modified,
        }));
    }

    let size = match (remote_len, approx_mb) {
        (Some(n), _) => human_bytes(n),
        (None, Some(mb)) => format!("~{mb} MB"),
        (None, None) => "tamanho desconhecido".into(),
    };
    println!("  baixando {url} ({size})\n  para {}", path.display());
    let resp = agent
        .get(url)
        .call()
        .with_context(|| format!("falha ao baixar {url}"))?;
    let part = with_suffix(path, ".part");
    let mut out = BufWriter::new(
        File::create(&part).with_context(|| format!("não consegui criar {}", part.display()))?,
    );
    let mut reader = resp.into_body().into_reader();
    copy_with_progress(&mut reader, &mut out, remote_len)
        .with_context(|| format!("download de {url} interrompido"))?;
    out.flush()?;
    drop(out);
    let got = fs::metadata(&part)?.len();
    if let Some(expected) = remote_len
        && got != expected
    {
        bail!("download incompleto: {got} de {expected} bytes; rode de novo");
    }
    fs::rename(&part, path)?;
    fs::write(
        info_path(path),
        format!("{url}\n{}\n", last_modified.clone().unwrap_or_default()),
    )?;
    Ok(Fetched::Done(Downloaded {
        path: path.to_path_buf(),
        url: url.to_string(),
        last_modified,
    }))
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(suffix);
    PathBuf::from(p)
}

fn copy_with_progress(
    r: &mut impl Read,
    w: &mut impl Write,
    total: Option<u64>,
) -> io::Result<u64> {
    let start = Instant::now();
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    let mut next_report = 0u64;
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        w.write_all(&buf[..n])?;
        done += n as u64;
        if done >= next_report {
            let secs = start.elapsed().as_secs_f64().max(0.001);
            let speed = done as f64 / secs / 1_048_576.0;
            match total {
                Some(t) if t > 0 => print!(
                    "\r  {:>5.1}%  {} de {}  {speed:.1} MB/s   ",
                    done as f64 * 100.0 / t as f64,
                    human_bytes(done),
                    human_bytes(t)
                ),
                _ => print!("\r  {}  {speed:.1} MB/s   ", human_bytes(done)),
            }
            let _ = io::stdout().flush();
            next_report = done + 8 * 1_048_576;
        }
    }
    println!();
    Ok(done)
}

pub fn human_bytes(n: u64) -> String {
    const MB: f64 = 1_048_576.0;
    let n = n as f64;
    if n >= 1024.0 * MB {
        format!("{:.2} GB", n / (1024.0 * MB))
    } else {
        format!("{:.1} MB", n / MB)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_a_source() {
        for &lang in Language::ALL {
            let s = sources(lang);
            assert!(!s.is_empty());
            assert!(s.iter().all(|s| s.url.starts_with("https://kaikki.org/")));
        }
    }

    #[test]
    fn human_bytes_formats() {
        assert_eq!(human_bytes(38 * 1_048_576), "38.0 MB");
        assert_eq!(human_bytes(3 * 1_073_741_824), "3.00 GB");
    }
}
