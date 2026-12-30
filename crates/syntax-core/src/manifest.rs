//! O que o app sabe de cada modelo antes de baixar: de onde vem, o SHA-256,
//! os rótulos e onde está cada matriz dentro do arquivo do PyTorch.
//!
//! Os modelos são os do COMBO-NLP (CLARIN-PL): XLM-RoBERTa base com cabeças
//! de classe, traços, lema e dependência, treinados no Porttinari (português
//! do Brasil) e no English EWT. A revisão é fixa, então as posições também.

use std::collections::HashMap;
use std::sync::OnceLock;

use lang_detect::Lang;
use serde::{Deserialize, Serialize};

/// Uma matriz do modelo: nome, formato e posição em bytes no arquivo.
#[derive(Debug, Clone, Deserialize)]
pub struct Source(pub String, pub Vec<usize>, pub u64);

/// Rótulos do modelo; vão junto no arquivo convertido.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Labels {
    pub upos: Vec<String>,
    /// Traço ("Gender") e os valores dele, na ordem do modelo.
    pub feats: Vec<(String, Vec<String>)>,
    /// Combinações de traços vistas no treino, por classe.
    pub valid_feats: HashMap<String, Vec<Vec<usize>>>,
    pub deprels: Vec<String>,
    pub chars: Vec<String>,
    pub max_word_chars: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub language: Lang,
    pub repo: String,
    pub revision: String,
    pub file: String,
    pub size: u64,
    pub sha256: String,
    #[serde(flatten)]
    pub labels: Labels,
    /// Em ordem de posição: o arquivo é lido uma vez só, do começo ao fim.
    pub tensors: Vec<Source>,
}

impl Manifest {
    /// O modelo do idioma, se houver (hoje, português e inglês).
    pub fn get(lang: Lang) -> Option<&'static Manifest> {
        static PT: OnceLock<Manifest> = OnceLock::new();
        static EN: OnceLock<Manifest> = OnceLock::new();
        let load = |json: &str| serde_json::from_str(json).expect("manifesto do modelo inválido");
        match lang {
            Lang::Pt => Some(PT.get_or_init(|| load(include_str!("../manifests/pt.json")))),
            Lang::En => Some(EN.get_or_init(|| load(include_str!("../manifests/en.json")))),
            _ => None,
        }
    }

    pub fn url(&self) -> String {
        format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            self.repo, self.revision, self.file
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifests_are_consistent() {
        for lang in [Lang::Pt, Lang::En] {
            let m = Manifest::get(lang).unwrap();
            assert_eq!(m.language, lang);
            let mut end = 0;
            for Source(name, shape, offset) in &m.tensors {
                assert!(*offset >= end, "{name} fora de ordem");
                end = offset + 4 * shape.iter().product::<usize>() as u64;
            }
            assert!(end <= m.size);
            assert_eq!(&m.labels.chars[..4], ["<PAD>", "<UNK>", "<SOS>", "<EOS>"]);
        }
        assert!(Manifest::get(Lang::Fr).is_none());
    }
}
