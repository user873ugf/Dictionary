//! Modelos de tradução (fase 5): baixa os OPUS-MT do Hugging Face e
//! converte para o formato do CTranslate2 em int8, que o `translate-core`
//! carrega.
//!
//! A conversão só existe em Python (`ct2-transformers-converter`, do pacote
//! `ctranslate2`), então este comando cria um ambiente virtual em
//! `<dados>/downloads/conversor-modelos`, instala o conversor nele (com o
//! PyTorch só de CPU) e roda a conversão. Precisa só de um Python 3.10 ou
//! mais novo instalado; nada é instalado fora dessa pasta.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

/// Um modelo a converter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelSource {
    /// Pasta em `<dados>/models` (igual a `LanguagePair::model_dir`).
    pub dir: &'static str,
    /// Repositório no Hugging Face.
    pub repo: &'static str,
    /// Revisão a baixar (`None` = a principal).
    pub revision: Option<&'static str>,
    pub note: &'static str,
}

/// Os modelos EN↔PT.
pub const MODELS: &[ModelSource] = &[
    ModelSource {
        dir: "opus-mt-en-pt",
        repo: "Helsinki-NLP/opus-mt-tc-big-en-pt",
        revision: None,
        note: "inglês → português (Brasil e Portugal; o app usa o do Brasil), ~230 MB",
    },
    ModelSource {
        dir: "opus-mt-pt-en",
        // Não há um OPUS-MT só pt→en; o de línguas românicas → inglês
        // cobre o português. A revisão `refs/pr/6` é a mesma do modelo com
        // os pesos em safetensors: o arquivo antigo (pytorch_model.bin) não
        // abre nas versões novas do PyTorch.
        repo: "Helsinki-NLP/opus-mt-ROMANCE-en",
        revision: Some("refs/pr/6"),
        note: "português → inglês, ~80 MB",
    },
];

/// Pacotes Python do conversor.
const PIP_PACKAGES: &[&str] = &["ctranslate2", "transformers", "sentencepiece", "torch"];

/// Índice do PyTorch só de CPU. No Linux, o PyTorch do PyPI vem com CUDA
/// (alguns GB); no Windows e no Mac o do PyPI já é só de CPU.
const TORCH_CPU_INDEX: &str = "https://download.pytorch.org/whl/cpu";

/// Arquivo que marca o ambiente virtual como pronto.
const READY_MARKER: &str = "pronto.txt";

pub fn venv_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("downloads").join("conversor-modelos")
}

pub fn models_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("models")
}

/// Um executável do ambiente virtual (`python`, `ct2-transformers-converter`).
fn venv_exe(venv: &Path, name: &str) -> PathBuf {
    if cfg!(windows) {
        venv.join("Scripts").join(format!("{name}.exe"))
    } else {
        venv.join("bin").join(name)
    }
}

/// Acha um Python 3 no PATH (`python`, `python3` ou o `py` do Windows).
fn find_python(explicit: Option<&str>) -> Result<Vec<String>> {
    let candidates: Vec<Vec<String>> = match explicit {
        Some(p) => vec![vec![p.to_string()]],
        None => vec![
            vec!["python".into()],
            vec!["python3".into()],
            vec!["py".into(), "-3".into()],
        ],
    };
    for cmd in candidates {
        let out = Command::new(&cmd[0])
            .args(&cmd[1..])
            .arg("--version")
            .output();
        if let Ok(out) = out
            && out.status.success()
        {
            let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if version.starts_with("Python 3") {
                println!("Usando {version} ({})", cmd.join(" "));
                return Ok(cmd);
            }
        }
    }
    bail!(
        "Python 3 não encontrado. Instale o Python 3.10 ou mais novo (https://www.python.org/downloads/, \
         marcando \"Add python.exe to PATH\") ou passe o caminho com --python"
    )
}

fn run(cmd: &mut Command, what: &str) -> Result<()> {
    let status = cmd
        .status()
        .with_context(|| format!("não foi possível rodar: {what}"))?;
    if !status.success() {
        bail!("falhou ({status}): {what}");
    }
    Ok(())
}

/// Cria o ambiente virtual com o conversor, se ainda não existir.
fn ensure_converter(data_dir: &Path, python: Option<&str>, force: bool) -> Result<PathBuf> {
    let venv = venv_dir(data_dir);
    let py = venv_exe(&venv, "python");
    if !force && venv.join(READY_MARKER).is_file() && py.is_file() {
        return Ok(py);
    }
    let base = find_python(python)?;
    if !py.is_file() {
        println!("Criando o ambiente virtual em {}", venv.display());
        std::fs::create_dir_all(venv.parent().unwrap())?;
        run(
            Command::new(&base[0])
                .args(&base[1..])
                .args(["-m", "venv"])
                .arg(&venv),
            "python -m venv",
        )?;
    }
    println!(
        "Instalando o conversor ({}): alguns minutos na primeira vez",
        PIP_PACKAGES.join(", ")
    );
    let mut pip = Command::new(&py);
    pip.args(["-m", "pip", "install", "--upgrade", "--quiet"])
        .args(PIP_PACKAGES);
    if cfg!(target_os = "linux") {
        pip.args(["--extra-index-url", TORCH_CPU_INDEX]);
    }
    run(&mut pip, "pip install")?;
    std::fs::write(venv.join(READY_MARKER), PIP_PACKAGES.join("\n"))?;
    Ok(py)
}

/// O modelo já convertido está completo?
pub fn is_converted(dir: &Path) -> bool {
    ["model.bin", "config.json", "source.spm", "target.spm"]
        .iter()
        .all(|f| dir.join(f).is_file())
}

/// Baixa e converte os modelos que faltam (todos, com `force`).
pub fn convert_all(data_dir: &Path, python: Option<&str>, force: bool) -> Result<()> {
    let out_root = models_dir(data_dir);
    let pending: Vec<&ModelSource> = MODELS
        .iter()
        .filter(|m| force || !is_converted(&out_root.join(m.dir)))
        .collect();
    if pending.is_empty() {
        println!(
            "Os modelos já estão em {} (use --force para converter de novo).",
            out_root.display()
        );
        return Ok(());
    }
    ensure_converter(data_dir, python, force)?;
    let converter = venv_exe(&venv_dir(data_dir), "ct2-transformers-converter");
    std::fs::create_dir_all(&out_root)?;
    for m in pending {
        let start = Instant::now();
        println!("== {} ({}) ==", m.dir, m.note);
        let dest = out_root.join(m.dir);
        let tmp = out_root.join(format!("{}.tmp", m.dir));
        if tmp.exists() {
            std::fs::remove_dir_all(&tmp)?;
        }
        let mut cmd = Command::new(&converter);
        cmd.args(["--model", m.repo]);
        if let Some(rev) = m.revision {
            cmd.args(["--revision", rev]);
        }
        cmd.args(["--quantization", "int8", "--output_dir"])
            .arg(&tmp)
            .args(["--copy_files", "source.spm", "target.spm"]);
        run(&mut cmd, &format!("conversão de {}", m.repo))?;
        if !is_converted(&tmp) {
            bail!("a conversão de {} não gerou todos os arquivos", m.repo);
        }
        if dest.exists() {
            std::fs::remove_dir_all(&dest)?;
        }
        std::fs::rename(&tmp, &dest)?;
        println!(
            "{} pronto em {:.0} s: {}",
            m.dir,
            start.elapsed().as_secs_f64(),
            dest.display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_dirs_match_translate_core_names() {
        let dirs: Vec<&str> = MODELS.iter().map(|m| m.dir).collect();
        assert_eq!(dirs, ["opus-mt-en-pt", "opus-mt-pt-en"]);
    }

    #[test]
    fn detects_complete_model_dir() {
        let dir = std::env::temp_dir().join(format!("builder-models-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!is_converted(&dir));
        for f in ["model.bin", "config.json", "source.spm", "target.spm"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        assert!(is_converted(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
