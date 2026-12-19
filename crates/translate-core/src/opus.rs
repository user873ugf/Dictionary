//! Motor neural: modelos OPUS-MT convertidos para o CTranslate2 (int8),
//! rodando na CPU pelo `ct2rs`.
//!
//! Cada par fica numa pasta `models/opus-mt-<origem>-<destino>` dentro da
//! pasta de dados, com o que o `ct2-transformers-converter` gera
//! (`model.bin`, `config.json`, vocabulário) e os dois `.spm` do
//! SentencePiece copiados do modelo original. Veja o README, seção
//! "Tradutor (fase 5)".

use std::path::{Path, PathBuf};
use std::time::Instant;

use ct2rs::{ComputeType, Config, TranslationOptions};
use dict_core::Language;
use sentencepiece::SentencePieceProcessor;

use crate::{LanguagePair, TranslateError, Translator, segment};

/// Pares que o app procura na pasta de modelos.
pub const PAIRS: &[LanguagePair] = &[
    LanguagePair::new(Language::En, Language::Pt),
    LanguagePair::new(Language::Pt, Language::En),
];

/// Subpasta da pasta de dados onde ficam os modelos.
pub const MODELS_DIR: &str = "models";

/// Arquivos que precisam existir na pasta de um modelo.
const REQUIRED_FILES: &[&str] = &["model.bin", "source.spm", "target.spm"];

/// Tokens de idioma de destino dos modelos multilíngues do OPUS-MT, na
/// ordem de preferência. Só são usados se o vocabulário do modelo tiver o
/// token: modelos de um destino só não precisam. No `opus-mt-tc-big-en-pt`,
/// `>>pob<<` é o português do Brasil ("ônibus", "celular", "shopping") e
/// `>>por<<` o de Portugal ("autocarro", "telemóvel").
fn target_tokens(lang: Language) -> &'static [&'static str] {
    match lang {
        Language::Pt => &[">>pob<<", ">>por<<", ">>pt_br<<", ">>pt<<"],
        Language::En => &[">>eng<<", ">>en<<"],
    }
}

/// Tokenizador SentencePiece do OPUS-MT, com o token de idioma no começo
/// quando o modelo pede.
struct SpTokenizer {
    encoder: SentencePieceProcessor,
    decoder: SentencePieceProcessor,
    prefix: Option<String>,
}

impl ct2rs::Tokenizer for SpTokenizer {
    fn encode(&self, input: &str) -> anyhow::Result<Vec<String>> {
        let mut tokens: Vec<String> = self.prefix.iter().cloned().collect();
        tokens.extend(self.encoder.encode(input)?.into_iter().map(|p| p.piece));
        tokens.push("</s>".to_string());
        Ok(tokens)
    }

    fn decode(&self, tokens: Vec<String>) -> anyhow::Result<String> {
        Ok(self.decoder.decode_pieces(&tokens)?)
    }
}

/// Um modelo carregado.
pub struct OpusModel {
    pair: LanguagePair,
    path: PathBuf,
    prefix: Option<String>,
    translator: ct2rs::Translator<SpTokenizer>,
    load_ms: u64,
}

/// Informações de um modelo, para a interface.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ModelInfo {
    pub source: Language,
    pub target: Language,
    pub path: String,
    /// Token de idioma posto antes de cada frase (`>>por<<`), se houver.
    pub prefix: Option<String>,
    pub load_ms: u64,
}

/// Erro ao abrir um modelo.
#[derive(Debug, Clone)]
pub struct LoadError {
    pub path: PathBuf,
    pub message: String,
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.message)
    }
}

/// Número de threads da CPU para uma tradução. Mais de 8 quase não ajuda
/// numa frase curta e tira a CPU dos outros programas.
fn threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8)
}

impl OpusModel {
    /// Abre o modelo da pasta `dir` (que deve ter `model.bin` e os `.spm`).
    pub fn open(dir: &Path, pair: LanguagePair) -> Result<OpusModel, LoadError> {
        let err = |message: String| LoadError {
            path: dir.to_path_buf(),
            message,
        };
        for file in REQUIRED_FILES {
            if !dir.join(file).is_file() {
                return Err(err(format!("falta o arquivo {file}")));
            }
        }
        let start = Instant::now();
        let prefix = find_prefix(dir, pair.target);
        let tokenizer = SpTokenizer {
            encoder: SentencePieceProcessor::open(dir.join("source.spm"))
                .map_err(|e| err(format!("source.spm: {e}")))?,
            decoder: SentencePieceProcessor::open(dir.join("target.spm"))
                .map_err(|e| err(format!("target.spm: {e}")))?,
            prefix: prefix.clone(),
        };
        let config = Config {
            compute_type: ComputeType::INT8,
            num_threads_per_replica: threads(),
            ..Config::default()
        };
        let translator = ct2rs::Translator::with_tokenizer(dir, tokenizer, &config)
            .map_err(|e| err(e.to_string()))?;
        let mut model = OpusModel {
            pair,
            path: dir.to_path_buf(),
            prefix,
            translator,
            load_ms: 0,
        };
        // A primeira tradução prepara buffers e threads e sai bem mais
        // lenta; feita aqui, na carga em segundo plano, o primeiro atalho
        // do usuário já sai na velocidade normal.
        model
            .translate_sentences(&["Hello."])
            .map_err(|e| err(e.to_string()))?;
        model.load_ms = start.elapsed().as_millis() as u64;
        Ok(model)
    }

    pub fn pair(&self) -> LanguagePair {
        self.pair
    }

    pub fn info(&self) -> ModelInfo {
        ModelInfo {
            source: self.pair.source,
            target: self.pair.target,
            path: self.path.display().to_string(),
            prefix: self.prefix.clone(),
            load_ms: self.load_ms,
        }
    }

    /// Traduz várias frases de uma vez (em lote, mais rápido que uma a uma).
    pub fn translate_sentences(&self, sentences: &[&str]) -> Result<Vec<String>, TranslateError> {
        if sentences.is_empty() {
            return Ok(Vec::new());
        }
        let options = TranslationOptions {
            beam_size: 4,
            max_input_length: 512,
            max_decoding_length: 512,
            // Evita laços como "a a a a" em entradas estranhas.
            no_repeat_ngram_size: 4,
            ..TranslationOptions::default()
        };
        let results = self
            .translator
            .translate_batch(sentences, &options, None)
            .map_err(|e| TranslateError::Engine(e.to_string()))?;
        Ok(results.into_iter().map(|(text, _)| text).collect())
    }
}

/// Procura no vocabulário do modelo o token de idioma de destino.
fn find_prefix(dir: &Path, target: Language) -> Option<String> {
    let vocab: String = [
        "shared_vocabulary.json",
        "shared_vocabulary.txt",
        "target_vocabulary.json",
        "target_vocabulary.txt",
        "source_vocabulary.json",
        "source_vocabulary.txt",
    ]
    .iter()
    .filter_map(|f| std::fs::read_to_string(dir.join(f)).ok())
    .collect();
    target_tokens(target)
        .iter()
        .find(|t| vocab.contains(&format!("\"{t}\"")) || vocab.lines().any(|l| l.trim() == **t))
        .map(|t| t.to_string())
}

/// Pasta onde o modelo de um par deveria estar, dentro de `data_dir`.
pub fn model_path(data_dir: &Path, pair: LanguagePair) -> PathBuf {
    data_dir.join(MODELS_DIR).join(pair.model_dir())
}

/// Os modelos OPUS-MT encontrados nas pastas de dados.
#[derive(Default)]
pub struct OpusMt {
    models: Vec<OpusModel>,
}

impl OpusMt {
    /// Abre, para cada par de [`PAIRS`], o modelo da primeira pasta que o
    /// tiver. Pastas sem o modelo são ignoradas; modelos com defeito viram
    /// erros na lista devolvida.
    pub fn open_dirs(dirs: &[PathBuf]) -> (OpusMt, Vec<LoadError>) {
        let mut models = Vec::new();
        let mut errors = Vec::new();
        for &pair in PAIRS {
            let Some(dir) = dirs
                .iter()
                .map(|d| model_path(d, pair))
                .find(|p| p.is_dir())
            else {
                continue;
            };
            match OpusModel::open(&dir, pair) {
                Ok(m) => models.push(m),
                Err(e) => errors.push(e),
            }
        }
        (OpusMt { models }, errors)
    }

    pub fn models(&self) -> &[OpusModel] {
        &self.models
    }

    pub fn get(&self, pair: LanguagePair) -> Option<&OpusModel> {
        self.models.iter().find(|m| m.pair == pair)
    }
}

impl Translator for OpusMt {
    fn translate(&self, text: &str, pair: LanguagePair) -> Result<String, TranslateError> {
        if pair.source == pair.target {
            return Err(TranslateError::SameLanguage);
        }
        let model = self
            .get(pair)
            .ok_or(TranslateError::ModelUnavailable(pair))?;
        let pieces = segment::split(text);
        let sentences = segment::sentences(&pieces);
        let translated = model.translate_sentences(&sentences)?;
        Ok(segment::join(&pieces, &translated))
    }
}
