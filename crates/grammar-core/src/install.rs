//! Pacote opcional do corretor: o LanguageTool e um Java só para ele.
//!
//! Fica numa pasta `languagetool/` ao lado dos dicionários:
//!
//! ```text
//! languagetool/
//!   LanguageTool-6.6/languagetool-server.jar   (e as outras bibliotecas)
//!   jre/jdk-21…-jre/bin/java(.exe)             (Eclipse Temurin)
//!   version.txt
//! ```
//!
//! A instalação baixa tudo numa pasta temporária (`languagetool.partial`) e
//! só a renomeia no fim, então uma instalação interrompida não deixa um
//! pacote pela metade.

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Nome da pasta do pacote dentro da pasta de dados.
pub const DIR_NAME: &str = "languagetool";

/// Versão do LanguageTool baixada. A 6.6 é a última publicada como `.zip`
/// pronto para rodar (as seguintes saem só no Maven Central).
pub const LT_VERSION: &str = "6.6";
pub const LT_URL: &str = "https://languagetool.org/download/LanguageTool-6.6.zip";
/// Tamanho aproximado do `.zip`, mostrado antes de baixar.
pub const LT_APPROX_MB: u32 = 260;

/// Versão do Java (o LanguageTool 6 pede 17 ou mais nova).
pub const JAVA_MAJOR: u32 = 21;
pub const JAVA_APPROX_MB: u32 = 50;

/// Uma instalação encontrada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Install {
    pub root: PathBuf,
    pub server_jar: PathBuf,
    /// Java da pasta do pacote, se houver. Sem ele, usa o do sistema.
    pub java: Option<PathBuf>,
    pub version: Option<String>,
}

fn java_name() -> &'static str {
    if cfg!(windows) { "java.exe" } else { "java" }
}

/// Procura `bin/java` até alguns níveis abaixo de `dir`
/// (`jre/jdk-21-jre/bin/java`, `jre/jdk-21-jre/Contents/Home/bin/java` no Mac).
fn find_java(dir: &Path, depth: u32) -> Option<PathBuf> {
    let candidate = dir.join("bin").join(java_name());
    if candidate.is_file() {
        return Some(candidate);
    }
    if depth == 0 {
        return None;
    }
    let mut entries: Vec<_> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    entries
        .into_iter()
        .filter(|p| p.is_dir())
        .find_map(|p| find_java(&p, depth - 1))
}

fn find_server_jar(root: &Path) -> Option<PathBuf> {
    let direct = root.join("languagetool-server.jar");
    if direct.is_file() {
        return Some(direct);
    }
    let mut entries: Vec<_> = fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    // A versão mais nova primeiro, se houver mais de uma.
    entries.sort();
    entries.reverse();
    entries
        .into_iter()
        .map(|p| p.join("languagetool-server.jar"))
        .find(|p| p.is_file())
}

/// Procura o pacote em `<dir>/languagetool` para cada pasta, na ordem.
pub fn find_install(dirs: &[PathBuf]) -> Option<Install> {
    dirs.iter().find_map(|dir| {
        let root = dir.join(DIR_NAME);
        let server_jar = find_server_jar(&root)?;
        Some(Install {
            java: find_java(&root.join("jre"), 4),
            version: fs::read_to_string(root.join("version.txt"))
                .ok()
                .map(|s| s.trim().to_string()),
            server_jar,
            root,
        })
    })
}

/// Etapa da instalação.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    DownloadJava,
    DownloadLanguageTool,
    Extract,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub step: Step,
    pub done: u64,
    pub total: Option<u64>,
}

#[derive(Debug, Clone, Copy)]
pub struct InstallOptions {
    /// Baixar o Java junto (padrão). Sem ele, o corretor usa o Java do sistema.
    pub with_java: bool,
}

impl Default for InstallOptions {
    fn default() -> Self {
        InstallOptions { with_java: true }
    }
}

pub const CANCELLED: &str = "Instalação cancelada.";

fn agent() -> ureq::Agent {
    // ring como provedor do rustls, como no resto do projeto (compila no
    // Windows sem NASM/CMake).
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    ureq::Agent::config_builder()
        .user_agent(concat!("dicionario/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
}

fn os_arch() -> Result<(&'static str, &'static str), String> {
    let os = match std::env::consts::OS {
        "windows" => "windows",
        "linux" => "linux",
        "macos" => "mac",
        other => return Err(format!("sem Java pronto para {other}")),
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "aarch64",
        other => return Err(format!("sem Java pronto para {other}")),
    };
    Ok((os, arch))
}

#[derive(Debug, Deserialize)]
struct AdoptiumAsset {
    binary: AdoptiumBinary,
}

#[derive(Debug, Deserialize)]
struct AdoptiumBinary {
    package: AdoptiumPackage,
}

/// Arquivo do Java a baixar, com o SHA-256 publicado pelo Adoptium.
#[derive(Debug, Clone, Deserialize)]
pub struct AdoptiumPackage {
    pub name: String,
    pub link: String,
    pub checksum: String,
    pub size: u64,
}

/// Consulta na API do Adoptium o JRE mais recente para este sistema.
pub fn java_package(agent: &ureq::Agent) -> Result<AdoptiumPackage, String> {
    let (os, arch) = os_arch()?;
    let url = format!(
        "https://api.adoptium.net/v3/assets/latest/{JAVA_MAJOR}/hotspot?architecture={arch}&image_type=jre&os={os}&vendor=eclipse"
    );
    let body = agent
        .get(&url)
        .call()
        .map_err(|e| format!("não consegui consultar o Java no Adoptium: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    parse_adoptium(&body)
}

pub fn parse_adoptium(json: &str) -> Result<AdoptiumPackage, String> {
    let list: Vec<AdoptiumAsset> =
        serde_json::from_str(json).map_err(|e| format!("resposta inesperada do Adoptium: {e}"))?;
    list.into_iter()
        .map(|a| a.binary.package)
        .find(|p| p.name.ends_with(".zip") || p.name.ends_with(".tar.gz"))
        .ok_or_else(|| "o Adoptium não tem um Java para este sistema".to_string())
}

/// Baixa `url` para `path`, avisando o progresso. Devolve o SHA-256.
fn download(
    agent: &ureq::Agent,
    url: &str,
    path: &Path,
    step: Step,
    expected_size: Option<u64>,
    progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<String, String> {
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("falha ao baixar {url}: {e}"))?;
    let total = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .or(expected_size);
    let mut reader = resp.into_body().into_reader();
    let mut out = BufWriter::new(File::create(path).map_err(|e| e.to_string())?);
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    let mut last_report = 0u64;
    progress(Progress { step, done, total });
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("download de {url} interrompido: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        if done - last_report >= 1 << 20 {
            last_report = done;
            progress(Progress { step, done, total });
        }
    }
    out.flush().map_err(|e| e.to_string())?;
    if let Some(t) = total
        && t != done
    {
        return Err(format!("download incompleto de {url}: {done} de {t} bytes"));
    }
    progress(Progress { step, done, total });
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Extrai um `.zip` ou `.tar.gz` em `dest`. Os dois formatos recusam
/// caminhos que sairiam da pasta (`../`).
pub fn extract(archive: &Path, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let name = archive.to_string_lossy();
    let file = File::open(archive).map_err(|e| e.to_string())?;
    if name.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(BufReader::new(file))
            .map_err(|e| format!("arquivo corrompido {}: {e}", archive.display()))?;
        zip.extract(dest)
            .map_err(|e| format!("não consegui extrair {}: {e}", archive.display()))
    } else if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        let gz = flate2::read::GzDecoder::new(BufReader::new(file));
        tar::Archive::new(gz)
            .unpack(dest)
            .map_err(|e| format!("não consegui extrair {}: {e}", archive.display()))
    } else {
        Err(format!("formato não suportado: {}", archive.display()))
    }
}

/// Baixa e instala o pacote em `<data_dir>/languagetool`, trocando uma
/// instalação anterior. `progress` é chamado a cada MB baixado; `cancel`
/// interrompe a instalação.
pub fn install(
    data_dir: &Path,
    options: InstallOptions,
    progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<Install, String> {
    let staging = data_dir.join(format!("{DIR_NAME}.partial"));
    let result = install_into(&staging, options, progress, cancel);
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }
    let target = data_dir.join(DIR_NAME);
    if target.exists() {
        let old = data_dir.join(format!("{DIR_NAME}.old"));
        let _ = fs::remove_dir_all(&old);
        fs::rename(&target, &old)
            .map_err(|e| format!("não consegui trocar a instalação anterior: {e}"))?;
        let _ = fs::remove_dir_all(&old);
    }
    fs::rename(&staging, &target).map_err(|e| e.to_string())?;
    progress(Progress {
        step: Step::Done,
        done: 0,
        total: None,
    });
    find_install(&[data_dir.to_path_buf()])
        .ok_or_else(|| "o pacote foi extraído, mas o languagetool-server.jar não apareceu".into())
}

fn install_into(
    staging: &Path,
    options: InstallOptions,
    progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<(), String> {
    let _ = fs::remove_dir_all(staging);
    let downloads = staging.join("downloads");
    fs::create_dir_all(&downloads)
        .map_err(|e| format!("não consegui criar {}: {e}", downloads.display()))?;
    let agent = agent();

    let mut archives = Vec::new();
    if options.with_java {
        let package = java_package(&agent)?;
        let path = downloads.join(&package.name);
        let sha = download(
            &agent,
            &package.link,
            &path,
            Step::DownloadJava,
            Some(package.size),
            progress,
            cancel,
        )?;
        if !sha.eq_ignore_ascii_case(&package.checksum) {
            return Err(format!(
                "o Java baixado não confere com o SHA-256 publicado ({sha} ≠ {})",
                package.checksum
            ));
        }
        archives.push((path, staging.join("jre")));
    }
    let lt = downloads.join(format!("LanguageTool-{LT_VERSION}.zip"));
    download(
        &agent,
        LT_URL,
        &lt,
        Step::DownloadLanguageTool,
        None,
        progress,
        cancel,
    )?;
    archives.push((lt, staging.to_path_buf()));

    progress(Progress {
        step: Step::Extract,
        done: 0,
        total: None,
    });
    for (archive, dest) in archives {
        if cancel.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        extract(&archive, &dest)?;
    }
    let _ = fs::remove_dir_all(&downloads);
    fs::write(staging.join("version.txt"), LT_VERSION).map_err(|e| e.to_string())?;
    if find_server_jar(staging).is_none() {
        return Err("o .zip do LanguageTool não tem o languagetool-server.jar".into());
    }
    Ok(())
}

/// Apaga o pacote de `data_dir`.
pub fn uninstall(data_dir: &Path) -> Result<(), String> {
    let root = data_dir.join(DIR_NAME);
    if root.exists() {
        fs::remove_dir_all(&root).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("grammar-core-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_jar_and_bundled_java() {
        let data = temp("find");
        assert_eq!(find_install(std::slice::from_ref(&data)), None);
        let root = data.join(DIR_NAME);
        fs::create_dir_all(root.join("LanguageTool-6.6")).unwrap();
        fs::write(root.join("LanguageTool-6.6/languagetool-server.jar"), "").unwrap();
        let bin = root.join("jre/jdk-21.0.5+11-jre/bin");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join(java_name()), "").unwrap();
        fs::write(root.join("version.txt"), "6.6\n").unwrap();

        let found = find_install(&[data.join("nada"), data.clone()]).unwrap();
        assert_eq!(
            found.server_jar,
            root.join("LanguageTool-6.6/languagetool-server.jar")
        );
        assert_eq!(found.java, Some(bin.join(java_name())));
        assert_eq!(found.version.as_deref(), Some("6.6"));
        uninstall(&data).unwrap();
        assert_eq!(find_install(std::slice::from_ref(&data)), None);
        let _ = fs::remove_dir_all(&data);
    }

    #[test]
    fn extracts_zip_and_tar_gz() {
        let dir = temp("extract");
        let zip_path = dir.join("a.zip");
        {
            let mut w = zip::ZipWriter::new(File::create(&zip_path).unwrap());
            w.start_file(
                "LanguageTool-6.6/languagetool-server.jar",
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            w.write_all(b"jar").unwrap();
            w.finish().unwrap();
        }
        extract(&zip_path, &dir.join("out")).unwrap();
        assert!(find_server_jar(&dir.join("out")).is_some());

        let tar_path = dir.join("j.tar.gz");
        {
            let gz = flate2::write::GzEncoder::new(
                File::create(&tar_path).unwrap(),
                flate2::Compression::fast(),
            );
            let mut b = tar::Builder::new(gz);
            let data = b"#!/bin/sh\n";
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o755);
            h.set_cksum();
            b.append_data(
                &mut h,
                format!("jdk-21-jre/Contents/Home/bin/{}", java_name()),
                &data[..],
            )
            .unwrap();
            b.into_inner().unwrap().finish().unwrap();
        }
        extract(&tar_path, &dir.join("jre")).unwrap();
        assert!(find_java(&dir.join("jre"), 4).is_some());
        assert!(extract(&dir.join("x.rar"), &dir.join("o")).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_adoptium_answer() {
        let json = r#"[{"binary":{"architecture":"x64","os":"windows","package":{"checksum":"ab12","link":"https://github.com/adoptium/temurin21-binaries/releases/download/x/OpenJDK21U-jre_x64_windows_hotspot_21.0.5_11.zip","name":"OpenJDK21U-jre_x64_windows_hotspot_21.0.5_11.zip","size":47000000}},"release_name":"jdk-21.0.5+11"}]"#;
        let p = parse_adoptium(json).unwrap();
        assert_eq!(p.checksum, "ab12");
        assert!(p.name.ends_with(".zip"));
        assert!(parse_adoptium("[]").is_err());
    }
}
