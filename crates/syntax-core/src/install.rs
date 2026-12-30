//! Baixar e guardar os modelos, um arquivo por idioma:
//!
//! ```text
//! raio-x/
//!   sentencepiece.bpe.model   (divide as palavras em pedaços; serve aos dois)
//!   pt-1a2b3c4d.raiox         (o começo da revisão do modelo)
//!   en-5e6f7a8b.raiox
//! ```
//!
//! O modelo original tem mais de 1 GB e nunca é gravado: é convertido
//! enquanto chega ([`pack::convert`]). Se a conexão cair, o download
//! continua de onde parou.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use lang_detect::Lang;
use sha2::{Digest, Sha256};

use crate::manifest::Manifest;
use crate::pack::{self, CANCELLED};

/// Pasta dos modelos dentro da pasta de dados.
pub const DIR_NAME: &str = "raio-x";
/// Idiomas que têm modelo.
pub const LANGUAGES: [Lang; 2] = [Lang::Pt, Lang::En];
/// Tamanho aproximado de cada idioma depois de pronto.
pub const DISK_MB: u32 = 290;

const PIECES: &str = "sentencepiece.bpe.model";
const PIECES_URL: &str = "https://huggingface.co/FacebookAI/xlm-roberta-base/resolve/e73636d4f797dec63c3081bb6ed5c7b0bb3f2089/sentencepiece.bpe.model";
const PIECES_SIZE: u64 = 5_069_051;
const PIECES_SHA256: &str = "cfc8146abe2a0488e9e2a0c56de7952f7c11ab059eca145a0a727afce0db2865";

/// Quedas seguidas, sem receber nada entre elas, até desistir.
const MAX_RETRIES: u32 = 6;
/// Cada conexão dura no máximo isto; depois o download continua em outra.
/// Assim uma conexão travada não para tudo.
const CONNECTION_TIME: Duration = Duration::from_secs(120);

/// Arquivos de um idioma instalado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Files {
    pub model: PathBuf,
    pub pieces: PathBuf,
}

/// Bytes a baixar para um idioma.
pub fn download_size(lang: Lang) -> u64 {
    Manifest::get(lang).map_or(0, |m| m.size) + PIECES_SIZE
}

fn model_name(manifest: &Manifest) -> String {
    let revision = manifest.revision.get(..8).unwrap_or(&manifest.revision);
    format!("{}-{revision}.raiox", manifest.language.code())
}

/// Procura o modelo do idioma nas pastas de dados, na ordem.
pub fn find(dirs: &[PathBuf], lang: Lang) -> Option<Files> {
    let name = model_name(Manifest::get(lang)?);
    dirs.iter().find_map(|dir| {
        let files = Files {
            model: dir.join(DIR_NAME).join(&name),
            pieces: dir.join(DIR_NAME).join(PIECES),
        };
        (files.model.is_file() && files.pieces.is_file()).then_some(files)
    })
}

/// Abre o arquivo remoto a partir de um byte.
type Open<'a> = dyn FnMut(u64) -> io::Result<Box<dyn Read>> + 'a;

/// Download que se reconecta sozinho quando a conexão cai.
struct Resuming<'a> {
    open: &'a mut Open<'a>,
    body: Option<Box<dyn Read>>,
    pos: u64,
    size: u64,
    failures: u32,
    pause: Duration,
    cancel: &'a AtomicBool,
}

impl<'a> Resuming<'a> {
    fn new(open: &'a mut Open<'a>, size: u64, cancel: &'a AtomicBool) -> Resuming<'a> {
        Resuming {
            open,
            body: None,
            pos: 0,
            size,
            failures: 0,
            pause: Duration::from_secs(1),
            cancel,
        }
    }

    fn attempt(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.body.is_none() {
            self.body = Some((self.open)(self.pos)?);
        }
        match self.body.as_mut().map(|b| b.read(buf)) {
            Some(Ok(0)) => Err(io::ErrorKind::UnexpectedEof.into()),
            Some(result) => result,
            None => Ok(0),
        }
    }
}

impl Read for Resuming<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.size || buf.is_empty() {
            return Ok(0);
        }
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(io::Error::other(CANCELLED));
            }
            match self.attempt(buf) {
                Ok(n) => {
                    self.failures = 0;
                    self.pos += n as u64;
                    return Ok(n);
                }
                Err(e) => {
                    self.body = None;
                    self.failures += 1;
                    if self.failures >= MAX_RETRIES {
                        return Err(e);
                    }
                    std::thread::sleep(self.pause * self.failures);
                }
            }
        }
    }
}

fn agent() -> ureq::Agent {
    // ring como provedor do rustls, como no resto do projeto.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    ureq::Agent::config_builder()
        .user_agent(concat!("dicionario/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(CONNECTION_TIME))
        .build()
        .new_agent()
}

/// Pede `url` a partir do byte `from`.
fn open_url(agent: &ureq::Agent, url: &str, from: u64) -> io::Result<Box<dyn Read>> {
    let response = agent
        .get(url)
        .header("range", format!("bytes={from}-"))
        .call()
        .map_err(io::Error::other)?;
    if from > 0 && response.status().as_u16() != 206 {
        return Err(io::Error::other(
            "o servidor não deixou continuar o download",
        ));
    }
    Ok(Box::new(response.into_body().into_reader()))
}

fn install_pieces(agent: &ureq::Agent, dir: &Path, cancel: &AtomicBool) -> Result<(), String> {
    let path = dir.join(PIECES);
    if path.is_file() {
        return Ok(());
    }
    let mut open = |from| open_url(agent, PIECES_URL, from);
    let mut data = Vec::new();
    Resuming::new(&mut open, PIECES_SIZE, cancel)
        .read_to_end(&mut data)
        .map_err(|e| download_error(&e))?;
    let sha: String = Sha256::digest(&data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if sha != PIECES_SHA256 {
        return Err("o arquivo baixado não confere com o SHA-256 esperado".into());
    }
    let partial = dir.join(format!("{PIECES}.partial"));
    fs::write(&partial, data).map_err(|e| e.to_string())?;
    fs::rename(&partial, path).map_err(|e| e.to_string())
}

fn download_error(e: &io::Error) -> String {
    let text = e.to_string();
    if text == CANCELLED {
        text
    } else {
        format!("falha ao baixar o modelo: {text}")
    }
}

/// Baixa e converte o modelo de um idioma para `<data_dir>/raio-x`.
/// `progress` recebe os bytes já baixados, de [`download_size`].
pub fn install(
    data_dir: &Path,
    lang: Lang,
    progress: &mut dyn FnMut(u64),
    cancel: &AtomicBool,
) -> Result<(), String> {
    let manifest = Manifest::get(lang).ok_or("não há modelo para este idioma")?;
    let dir = data_dir.join(DIR_NAME);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let agent = agent();
    progress(0);
    install_pieces(&agent, &dir, cancel)?;
    progress(PIECES_SIZE);

    let name = model_name(manifest);
    let partial = dir.join(format!("{name}.partial"));
    let url = manifest.url();
    let mut open = |from| open_url(&agent, &url, from);
    let mut reader = Resuming::new(&mut open, manifest.size, cancel);
    let result = pack::convert(
        manifest,
        &mut reader,
        &partial,
        &mut |done| progress(PIECES_SIZE + done),
        cancel,
    );
    if let Err(e) = result {
        let _ = fs::remove_file(&partial);
        return Err(e);
    }
    remove_models(&dir, lang)?;
    fs::rename(&partial, dir.join(name)).map_err(|e| e.to_string())
}

/// Apaga os modelos prontos do idioma, de qualquer revisão.
fn remove_models(dir: &Path, lang: Lang) -> Result<(), String> {
    let prefix = format!("{}-", lang.code());
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(&prefix) && name.ends_with(".raiox") {
            fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Apaga o modelo de um idioma.
pub fn uninstall(data_dir: &Path, lang: Lang) -> Result<(), String> {
    remove_models(&data_dir.join(DIR_NAME), lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Entrega até `limit` bytes por conexão e depois cai.
    fn flaky(data: &[u8], from: u64, limit: usize) -> Box<dyn Read> {
        struct Broken(io::Cursor<Vec<u8>>);
        impl Read for Broken {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                match self.0.read(buf)? {
                    0 => Err(io::ErrorKind::ConnectionReset.into()),
                    n => Ok(n),
                }
            }
        }
        let from = from as usize;
        let to = data.len().min(from + limit);
        Box::new(Broken(io::Cursor::new(data[from..to].to_vec())))
    }

    #[test]
    fn a_dropped_download_continues_where_it_stopped() {
        let data: Vec<u8> = (0..=255).cycle().take(1000).collect();
        let mut starts = Vec::new();
        let mut out = Vec::new();
        {
            let mut open = |from| {
                starts.push(from);
                Ok(flaky(&data, from, 300))
            };
            let cancel = AtomicBool::new(false);
            let mut r = Resuming::new(&mut open, 1000, &cancel);
            r.pause = Duration::ZERO;
            r.read_to_end(&mut out).unwrap();
        }
        assert_eq!(out, data);
        assert_eq!(starts, [0, 300, 600, 900]);
    }

    #[test]
    fn gives_up_after_repeated_failures_and_stops_when_cancelled() {
        let mut calls = 0;
        {
            let mut open = |_| {
                calls += 1;
                Err(io::ErrorKind::ConnectionRefused.into())
            };
            let cancel = AtomicBool::new(false);
            let mut r = Resuming::new(&mut open, 10, &cancel);
            r.pause = Duration::ZERO;
            assert!(r.read(&mut [0; 4]).is_err());
        }
        assert_eq!(calls, MAX_RETRIES);

        let mut open = |_| -> io::Result<Box<dyn Read>> { panic!("não devia baixar") };
        let cancel = AtomicBool::new(true);
        let error = Resuming::new(&mut open, 10, &cancel)
            .read(&mut [0; 4])
            .unwrap_err();
        assert_eq!(download_error(&error), CANCELLED);
    }

    #[test]
    fn finds_and_removes_only_the_current_language() {
        let base = std::env::temp_dir().join(format!("raio-x-{}", std::process::id()));
        let dir = base.join(DIR_NAME);
        fs::create_dir_all(&dir).unwrap();
        let dirs = [base.join("vazia"), base.clone()];
        let pt = dir.join(model_name(Manifest::get(Lang::Pt).unwrap()));
        let en = dir.join(model_name(Manifest::get(Lang::En).unwrap()));
        for path in [&pt, &en] {
            fs::write(path, b"x").unwrap();
        }
        // Falta o arquivo dos pedaços.
        assert_eq!(find(&dirs, Lang::Pt), None);
        fs::write(dir.join(PIECES), b"x").unwrap();
        assert_eq!(find(&dirs, Lang::Pt).unwrap().model, pt);
        uninstall(&base, Lang::Pt).unwrap();
        assert_eq!(find(&dirs, Lang::Pt), None);
        assert!(find(&dirs, Lang::En).is_some());
        fs::remove_dir_all(&base).unwrap();
    }
}
