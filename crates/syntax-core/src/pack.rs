//! Arquivo do modelo no disco do app: um cabeçalho JSON e as matrizes.
//!
//! As matrizes grandes ficam em 8 bits, com uma escala por linha (cerca de
//! um quarto do tamanho original e a mesma qualidade); o resto fica em f32.
//! A tabela de palavras, que é dois terços do modelo, nem vai para a
//! memória: cada linha é lida do disco quando a palavra aparece.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::manifest::{Labels, Manifest, Source};

const MAGIC: &[u8; 8] = b"RAIOX001";
/// Matrizes de duas dimensões a partir deste tamanho vão em 8 bits.
const QUANTIZE_FROM: usize = 100_000;
/// O cabeçalho ocupa um espaço fixo, para ser escrito por último.
const HEADER_SPACE: u64 = 256 * 1024;

pub const CANCELLED: &str = "Instalação cancelada.";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    shape: Vec<usize>,
    offset: u64,
    /// 8 bits com escala por linha (`false` = f32).
    i8: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Header {
    revision: String,
    labels: Labels,
    tensors: BTreeMap<String, Entry>,
}

/// Uma matriz na memória.
#[derive(Debug, Clone, Default)]
pub struct Tensor {
    pub shape: Vec<usize>,
    pub data: Vec<f32>,
}

/// O arquivo aberto.
pub struct Pack {
    file: File,
    header: Header,
}

fn quantized(shape: &[usize]) -> bool {
    shape.len() == 2 && shape.iter().product::<usize>() >= QUANTIZE_FROM
}

fn quantize_row(row: &[f32], out: &mut Vec<u8>) {
    let max = row.iter().fold(0f32, |m, v| m.max(v.abs()));
    let scale = if max > 0.0 { max / 127.0 } else { 1.0 };
    out.extend(scale.to_le_bytes());
    out.extend(row.iter().map(|v| (v / scale).round() as i8 as u8));
}

fn dequantize_row(bytes: &[u8], out: &mut Vec<f32>) {
    let scale = f32::from_le_bytes(bytes[..4].try_into().unwrap());
    out.extend(bytes[4..].iter().map(|b| *b as i8 as f32 * scale));
}

fn read_f32(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect()
}

/// Lê `reader` do começo ao fim contando os bytes e somando o SHA-256.
struct Stream<'a> {
    reader: &'a mut dyn Read,
    hasher: Sha256,
    pos: u64,
    progress: &'a mut dyn FnMut(u64),
    cancel: &'a AtomicBool,
}

impl Stream<'_> {
    fn fill(&mut self, buf: &mut [u8]) -> Result<(), String> {
        for chunk in buf.chunks_mut(1 << 20) {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(CANCELLED.into());
            }
            self.reader
                .read_exact(chunk)
                .map_err(|e| format!("o download do modelo parou: {e}"))?;
            self.hasher.update(&*chunk);
            self.pos += chunk.len() as u64;
            (self.progress)(self.pos);
        }
        Ok(())
    }

    fn skip_to(&mut self, target: u64) -> Result<(), String> {
        let mut left = target
            .checked_sub(self.pos)
            .ok_or("posições fora de ordem no modelo")?;
        let mut buf = vec![0; 1 << 16];
        while left > 0 {
            let n = left.min(buf.len() as u64) as usize;
            self.fill(&mut buf[..n])?;
            left -= n as u64;
        }
        Ok(())
    }
}

/// Converte o arquivo do PyTorch para o formato do app enquanto ele chega,
/// sem guardar o original. `out` só vale se a função devolver `Ok`.
pub fn convert(
    manifest: &Manifest,
    reader: &mut dyn Read,
    out: &Path,
    progress: &mut dyn FnMut(u64),
    cancel: &AtomicBool,
) -> Result<(), String> {
    let io = |e: std::io::Error| format!("não consegui gravar {}: {e}", out.display());
    let mut file = std::io::BufWriter::new(File::create(out).map_err(io)?);
    file.seek(std::io::SeekFrom::Start(HEADER_SPACE))
        .map_err(io)?;
    let mut at = HEADER_SPACE;
    let mut stream = Stream {
        reader,
        hasher: Sha256::new(),
        pos: 0,
        progress,
        cancel,
    };
    let mut tensors = BTreeMap::new();
    for Source(name, shape, offset) in &manifest.tensors {
        stream.skip_to(*offset)?;
        let i8 = quantized(shape);
        let cols = if i8 { shape[1] } else { shape.iter().product() };
        let rows = shape.iter().product::<usize>() / cols;
        let entry = Entry {
            shape: shape.clone(),
            offset: at,
            i8,
        };
        let mut raw = vec![0u8; cols * 4];
        let mut packed = Vec::with_capacity(cols * 4);
        for _ in 0..rows {
            stream.fill(&mut raw)?;
            packed.clear();
            if i8 {
                quantize_row(&read_f32(&raw), &mut packed);
            } else {
                packed.extend_from_slice(&raw);
            }
            file.write_all(&packed).map_err(io)?;
            at += packed.len() as u64;
        }
        tensors.insert(name.clone(), entry);
    }
    stream.skip_to(manifest.size)?;
    let sha: String = stream
        .hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if sha != manifest.sha256 {
        return Err("o modelo baixado não confere com o SHA-256 esperado".into());
    }

    let json = serde_json::to_vec(&Header {
        revision: manifest.revision.clone(),
        labels: manifest.labels.clone(),
        tensors,
    })
    .map_err(|e| e.to_string())?;
    if json.len() as u64 + 16 > HEADER_SPACE {
        return Err("o cabeçalho do modelo não coube no arquivo".into());
    }
    file.rewind().map_err(io)?;
    file.write_all(MAGIC).map_err(io)?;
    file.write_all(&(json.len() as u64).to_le_bytes())
        .map_err(io)?;
    file.write_all(&json).map_err(io)?;
    file.into_inner()
        .map_err(|e| io(e.into_error()))?
        .sync_all()
        .map_err(io)
}

impl Pack {
    pub fn open(path: &Path) -> Result<Pack, String> {
        let err = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
        let file = File::open(path).map_err(|e| err(&e))?;
        let mut head = [0u8; 16];
        file.read_exact_at(&mut head, 0).map_err(|e| err(&e))?;
        let len = u64::from_le_bytes(head[8..].try_into().unwrap());
        if &head[..8] != MAGIC || len > HEADER_SPACE {
            return Err(err(&"não é um modelo do Raio-X"));
        }
        let mut json = vec![0; len as usize];
        file.read_exact_at(&mut json, 16).map_err(|e| err(&e))?;
        let header = serde_json::from_slice(&json).map_err(|e| err(&e))?;
        Ok(Pack { file, header })
    }

    pub fn labels(&self) -> &Labels {
        &self.header.labels
    }

    pub fn revision(&self) -> &str {
        &self.header.revision
    }

    fn entry(&self, name: &str) -> Result<&Entry, String> {
        self.header
            .tensors
            .get(name)
            .ok_or_else(|| format!("falta {name} no modelo"))
    }

    fn bytes(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
        let mut buf = vec![0; len];
        self.file
            .read_exact_at(&mut buf, offset)
            .map_err(|e| format!("modelo incompleto: {e}"))?;
        Ok(buf)
    }

    /// Uma matriz inteira.
    pub fn tensor(&self, name: &str) -> Result<Tensor, String> {
        let e = self.entry(name)?;
        let total: usize = e.shape.iter().product();
        let data = if e.i8 {
            let stride = e.shape[1] + 4;
            let mut data = Vec::with_capacity(total);
            for row in self
                .bytes(e.offset, stride * e.shape[0])?
                .chunks_exact(stride)
            {
                dequantize_row(row, &mut data);
            }
            data
        } else {
            read_f32(&self.bytes(e.offset, total * 4)?)
        };
        Ok(Tensor {
            shape: e.shape.clone(),
            data,
        })
    }

    /// Uma linha de uma matriz em 8 bits, lida do disco.
    pub fn row(&self, name: &str, index: usize) -> Result<Vec<f32>, String> {
        let e = self.entry(name)?;
        if !e.i8 || index >= e.shape[0] {
            return Err(format!("linha {index} inválida em {name}"));
        }
        let stride = e.shape[1] + 4;
        let mut out = Vec::with_capacity(e.shape[1]);
        dequantize_row(
            &self.bytes(e.offset + (index * stride) as u64, stride)?,
            &mut out,
        );
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lang_detect::Lang;

    fn sample() -> (Manifest, Vec<u8>) {
        let big: Vec<f32> = (0..400 * 256)
            .map(|i| ((i % 509) as f32 - 254.0) / 100.0)
            .collect();
        let small = [1.5f32, -2.0, 0.25];
        let mut raw = vec![7u8; 64];
        raw.extend(big.iter().flat_map(|v| v.to_le_bytes()));
        raw.extend([9u8; 10]);
        let second = raw.len() as u64;
        raw.extend(small.iter().flat_map(|v| v.to_le_bytes()));
        raw.extend([1u8; 5]);
        let sha = Sha256::digest(&raw)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let manifest = Manifest {
            language: Lang::Pt,
            repo: String::new(),
            revision: "r1".into(),
            file: String::new(),
            size: raw.len() as u64,
            sha256: sha,
            labels: Labels::default(),
            tensors: vec![
                Source("big".into(), vec![400, 256], 64),
                Source("small".into(), vec![3], second),
            ],
        };
        (manifest, raw)
    }

    #[test]
    fn converts_and_reads_back() {
        let (manifest, raw) = sample();
        let path = std::env::temp_dir().join(format!("raiox-pack-{}", std::process::id()));
        let go = AtomicBool::new(false);
        let mut last = 0;
        convert(&manifest, &mut &raw[..], &path, &mut |n| last = n, &go).unwrap();
        assert_eq!(last, manifest.size);
        let pack = Pack::open(&path).unwrap();
        assert_eq!(pack.revision(), "r1");
        assert_eq!(pack.tensor("small").unwrap().data, [1.5, -2.0, 0.25]);
        let big = pack.tensor("big").unwrap();
        assert_eq!(big.shape, [400, 256]);
        for (i, v) in big.data.iter().enumerate() {
            let want = ((i % 509) as f32 - 254.0) / 100.0;
            assert!((v - want).abs() < 0.011, "{i}: {v} ≠ {want}");
        }
        assert_eq!(pack.row("big", 3).unwrap(), big.data[3 * 256..4 * 256]);
        assert!(pack.tensor("nada").is_err());
        assert!(pack.row("small", 0).is_err());

        // Arquivo trocado, cortado ou cancelado: não vale.
        let mut bad = raw.clone();
        bad[0] = 0;
        assert!(convert(&manifest, &mut &bad[..], &path, &mut |_| {}, &go).is_err());
        assert!(convert(&manifest, &mut &raw[..99], &path, &mut |_| {}, &go).is_err());
        let stop = AtomicBool::new(true);
        let e = convert(&manifest, &mut &raw[..], &path, &mut |_| {}, &stop);
        assert_eq!(e.unwrap_err(), CANCELLED);
        std::fs::write(&path, "outra coisa qualquer").unwrap();
        assert!(Pack::open(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }
}
