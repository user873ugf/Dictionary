//! A rede: XLM-RoBERTa base e as cabeças do COMBO-NLP (classe, traços,
//! dependência e lema), só com a multiplicação de matrizes do
//! `matrixmultiply`. Uma frase por vez, numa thread; quem chama divide as
//! frases entre as threads.

use sentencepiece::SentencePieceProcessor;

use crate::manifest::Labels;
use crate::pack::{Pack, Tensor};
use crate::tree;

const HIDDEN: usize = 768;
const HEADS: usize = 12;
const LAYERS: usize = 12;
/// Posições do modelo (514) menos as duas reservadas.
const MAX_PIECES: usize = 512;
const WORDS: &str = "encoder.embeddings.word_embeddings.weight";

/// Marcas do vocabulário do XLM-R.
const BOS: usize = 0;
const EOS: usize = 2;
const UNK: usize = 3;

/// Folga depois da palavra para o lema: "é" vira "ser".
const LEMMA_ROOM: usize = 8;

/// `x` (n × k) vezes a transposta de `w` (m × k) → n × m.
fn mul_t(x: &[f32], w: &[f32], n: usize, k: usize, m: usize) -> Vec<f32> {
    assert!(x.len() == n * k && w.len() == m * k);
    let mut out = vec![0f32; n * m];
    // SAFETY: os tamanhos foram conferidos acima e os passos descrevem
    // matrizes contíguas dentro deles.
    unsafe {
        matrixmultiply::sgemm(
            n,
            k,
            m,
            1.0,
            x.as_ptr(),
            k as isize,
            1,
            w.as_ptr(),
            1,
            k as isize,
            0.0,
            out.as_mut_ptr(),
            m as isize,
            1,
        );
    }
    out
}

/// `a` (n × k) vezes `b` (k × m) → n × m.
fn mul(a: &[f32], b: &[f32], n: usize, k: usize, m: usize) -> Vec<f32> {
    assert!(a.len() == n * k && b.len() == k * m);
    let mut out = vec![0f32; n * m];
    // SAFETY: como em `mul_t`.
    unsafe {
        matrixmultiply::sgemm(
            n,
            k,
            m,
            1.0,
            a.as_ptr(),
            k as isize,
            1,
            b.as_ptr(),
            m as isize,
            1,
            0.0,
            out.as_mut_ptr(),
            m as isize,
            1,
        );
    }
    out
}

fn gelu(v: &mut [f32]) {
    for x in v {
        // Função erro de Abramowitz e Stegun 7.1.26 (erro abaixo de 2e-7).
        let z = x.abs() * std::f32::consts::FRAC_1_SQRT_2;
        let t = 1.0 / (1.0 + 0.327_591_1 * z);
        let poly = t
            * (0.254_829_6
                + t * (-0.284_496_74 + t * (1.421_413_7 + t * (-1.453_152 + t * 1.061_405_4))));
        let tail = 0.5 * poly * (-z * z).exp();
        *x *= if *x >= 0.0 { 1.0 - tail } else { tail };
    }
}

fn softmax(v: &mut [f32]) {
    let max = v.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut sum = 0.0;
    for x in v.iter_mut() {
        *x = (*x - max).exp();
        sum += *x;
    }
    for x in v {
        *x /= sum;
    }
}

fn argmax(v: &[f32]) -> usize {
    (0..v.len()).fold(0, |best, i| if v[i] > v[best] { i } else { best })
}

struct Linear {
    w: Vec<f32>,
    b: Vec<f32>,
    inputs: usize,
}

impl Linear {
    fn load(pack: &Pack, name: &str) -> Result<Linear, String> {
        let w = pack.tensor(&format!("{name}.weight"))?;
        Ok(Linear {
            inputs: w.shape[1],
            b: pack.tensor(&format!("{name}.bias"))?.data,
            w: w.data,
        })
    }

    fn run(&self, x: &[f32]) -> Vec<f32> {
        let m = self.b.len();
        let mut out = mul_t(x, &self.w, x.len() / self.inputs, self.inputs, m);
        for row in out.chunks_exact_mut(m) {
            for (o, b) in row.iter_mut().zip(&self.b) {
                *o += b;
            }
        }
        out
    }
}

struct Norm {
    w: Vec<f32>,
    b: Vec<f32>,
}

impl Norm {
    fn load(pack: &Pack, name: &str) -> Result<Norm, String> {
        Ok(Norm {
            w: pack.tensor(&format!("{name}.weight"))?.data,
            b: pack.tensor(&format!("{name}.bias"))?.data,
        })
    }

    fn run(&self, x: &mut [f32]) {
        let n = self.w.len();
        for row in x.chunks_exact_mut(n) {
            let mean = row.iter().sum::<f32>() / n as f32;
            let var = row.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n as f32;
            let inv = 1.0 / (var + 1e-5).sqrt();
            for ((v, w), b) in row.iter_mut().zip(&self.w).zip(&self.b) {
                *v = (*v - mean) * inv * w + b;
            }
        }
    }
}

struct Layer {
    query: Linear,
    key: Linear,
    value: Linear,
    attention_out: Linear,
    attention_norm: Norm,
    up: Linear,
    down: Linear,
    norm: Norm,
}

impl Layer {
    fn load(pack: &Pack, i: usize) -> Result<Layer, String> {
        let name = |s: &str| format!("encoder.encoder.layer.{i}.{s}");
        Ok(Layer {
            query: Linear::load(pack, &name("attention.self.query"))?,
            key: Linear::load(pack, &name("attention.self.key"))?,
            value: Linear::load(pack, &name("attention.self.value"))?,
            attention_out: Linear::load(pack, &name("attention.output.dense"))?,
            attention_norm: Norm::load(pack, &name("attention.output.LayerNorm"))?,
            up: Linear::load(pack, &name("intermediate.dense"))?,
            down: Linear::load(pack, &name("output.dense"))?,
            norm: Norm::load(pack, &name("output.LayerNorm"))?,
        })
    }

    fn run(&self, mut x: Vec<f32>) -> Vec<f32> {
        const SIZE: usize = HIDDEN / HEADS;
        let n = x.len() / HIDDEN;
        let (q, k, v) = (self.query.run(&x), self.key.run(&x), self.value.run(&x));
        // As colunas de uma cabeça de atenção, juntas.
        let head = |m: &[f32], h: usize| -> Vec<f32> {
            m.as_chunks::<HIDDEN>()
                .0
                .iter()
                .flat_map(|row| &row[h * SIZE..(h + 1) * SIZE])
                .copied()
                .collect()
        };
        let mut context = vec![0f32; n * HIDDEN];
        for h in 0..HEADS {
            let mut scores = mul_t(&head(&q, h), &head(&k, h), n, SIZE, n);
            let scale = 1.0 / (SIZE as f32).sqrt();
            for row in scores.chunks_exact_mut(n) {
                row.iter_mut().for_each(|s| *s *= scale);
                softmax(row);
            }
            let part = mul(&scores, &head(&v, h), n, n, SIZE);
            for (row, src) in context
                .as_chunks_mut::<HIDDEN>()
                .0
                .iter_mut()
                .zip(part.as_chunks::<SIZE>().0)
            {
                row[h * SIZE..(h + 1) * SIZE].copy_from_slice(src);
            }
        }
        add(&mut x, &self.attention_out.run(&context));
        self.attention_norm.run(&mut x);
        let mut up = self.up.run(&x);
        gelu(&mut up);
        add(&mut x, &self.down.run(&up));
        self.norm.run(&mut x);
        x
    }
}

fn add(x: &mut [f32], y: &[f32]) {
    for (a, b) in x.iter_mut().zip(y) {
        *a += b;
    }
}

/// Camada + normalização + ReLU, das cabeças de dependência.
struct Mlp(Linear, Norm);

impl Mlp {
    fn load(pack: &Pack, name: &str) -> Result<Mlp, String> {
        Ok(Mlp(
            Linear::load(pack, &format!("dependency_head.{name}.0"))?,
            Norm::load(pack, &format!("dependency_head.{name}.1"))?,
        ))
    }

    /// Devolve com a coluna de 1 no fim, que a conta bilinear pede.
    fn run(&self, x: &[f32]) -> Vec<f32> {
        let mut y = self.0.run(x);
        self.1.run(&mut y);
        y.chunks_exact(self.0.b.len())
            .flat_map(|row| row.iter().map(|v| v.max(0.0)).chain([1.0]))
            .collect()
    }
}

struct Conv {
    w: Tensor,
    b: Vec<f32>,
    dilation: usize,
}

impl Conv {
    /// `x`: posições × canais, com o mesmo número de posições na saída.
    fn run(&self, x: &[f32]) -> Vec<f32> {
        let [out, inp, size] = self.w.shape[..] else {
            unreachable!("convolução com três dimensões")
        };
        let n = x.len() / inp;
        // Junta as posições vizinhas numa linha e vira uma multiplicação só.
        let mut rows = vec![0f32; n * inp * size];
        for t in 0..n {
            for s in 0..size {
                let from = (t + s * self.dilation).checked_sub((size / 2) * self.dilation);
                if let Some(from) = from.filter(|f| *f < n) {
                    for c in 0..inp {
                        rows[t * inp * size + c * size + s] = x[from * inp + c];
                    }
                }
            }
        }
        let mut y = mul_t(&rows, &self.w.data, n, inp * size, out);
        for row in y.chunks_exact_mut(out) {
            add(row, &self.b);
        }
        y
    }
}

/// Lema letra a letra: convoluções e uma GRU que relê o que já escreveu.
struct Lemmatizer {
    morpho: Linear,
    chars: Tensor,
    project: Linear,
    convs: Vec<Conv>,
    init: Linear,
    gru_in: Linear,
    gru_state: Linear,
    output: Linear,
}

impl Lemmatizer {
    fn load(pack: &Pack) -> Result<Lemmatizer, String> {
        let convs = [1, 2, 4, 1]
            .into_iter()
            .enumerate()
            .map(|(i, dilation)| {
                Ok(Conv {
                    w: pack.tensor(&format!("lemma_head.conv_layers.{i}.weight"))?,
                    b: pack
                        .tensor(&format!("lemma_head.conv_layers.{i}.bias"))?
                        .data,
                    dilation,
                })
            })
            .collect::<Result<_, String>>()?;
        let gru = |part: &str| -> Result<Linear, String> {
            let w = pack.tensor(&format!("lemma_head.gru_refine.weight_{part}"))?;
            Ok(Linear {
                inputs: w.shape[1],
                b: pack
                    .tensor(&format!("lemma_head.gru_refine.bias_{part}"))?
                    .data,
                w: w.data,
            })
        };
        Ok(Lemmatizer {
            morpho: Linear::load(pack, "morpho_to_lemma_proj.0")?,
            chars: pack.tensor("lemma_head.char_embedding.weight")?,
            project: Linear::load(pack, "lemma_head.input_projection.0")?,
            convs,
            init: Linear::load(pack, "lemma_head.h_init_proj.0")?,
            gru_in: gru("ih")?,
            gru_state: gru("hh")?,
            output: Linear::load(pack, "lemma_head.output_proj")?,
        })
    }

    fn embed(&self, id: usize) -> &[f32] {
        let n = self.chars.shape[1];
        &self.chars.data[id * n..(id + 1) * n]
    }

    /// `None` se a palavra tiver letras que o modelo não conhece.
    fn run(&self, labels: &Labels, form: &str, word: &[f32], morpho: &[f32]) -> Option<String> {
        const SOS: usize = 2;
        const END: usize = 3;
        let mut ids = Vec::new();
        for ch in form.chars() {
            let mut buf = [0; 4];
            let s: &str = ch.encode_utf8(&mut buf);
            ids.push(labels.chars.iter().position(|c| c == s)?);
        }
        if ids.len() + 1 > labels.max_word_chars {
            return None;
        }
        ids.push(END);
        ids.resize(ids.len() + LEMMA_ROOM, 0);

        let mut m = self.morpho.run(morpho);
        gelu(&mut m);
        let mut p = self.project.run(&[word, &m].concat());
        p.iter_mut().for_each(|v| *v = v.tanh());
        let mut x: Vec<f32> = ids
            .iter()
            .flat_map(|id| self.embed(*id).iter().chain(&p).copied())
            .collect();
        for (i, conv) in self.convs.iter().enumerate() {
            x = conv.run(&x);
            if i + 1 < self.convs.len() {
                gelu(&mut x);
            }
        }

        let letters = self.output.b.len();
        let mut h = self.init.run(&x[..letters]);
        h.iter_mut().for_each(|v| *v = v.tanh());
        let size = h.len();
        let sigmoid = |v: f32| 1.0 / (1.0 + (-v).exp());
        let mut previous = SOS;
        let mut lemma = String::new();
        for (t, id) in ids.iter().enumerate() {
            let input = [
                &x[t * letters..(t + 1) * letters],
                self.embed(previous),
                self.embed(*id),
            ]
            .concat();
            let a = self.gru_in.run(&input);
            let b = self.gru_state.run(&h);
            for i in 0..size {
                let reset = sigmoid(a[i] + b[i]);
                let update = sigmoid(a[size + i] + b[size + i]);
                let new = (a[2 * size + i] + reset * b[2 * size + i]).tanh();
                h[i] = (1.0 - update) * new + update * h[i];
            }
            previous = argmax(&self.output.run(&h));
            match previous {
                END => break,
                0..=2 => {}
                c => lemma.push_str(&labels.chars[c]),
            }
        }
        (!lemma.is_empty()).then_some(lemma)
    }
}

/// Uma palavra como o modelo a vê.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub upos: String,
    pub feats: Vec<(String, String)>,
    pub lemma: String,
    /// Índice da palavra de que esta depende (`None` = núcleo da frase).
    pub head: Option<usize>,
    pub deprel: String,
    /// Confiança (0 a 1) na classe e na função.
    pub upos_confidence: f32,
    pub deprel_confidence: f32,
}

/// Um modelo aberto.
pub struct Network {
    pack: Pack,
    pieces: SentencePieceProcessor,
    positions: Tensor,
    token_type: Vec<f32>,
    embed_norm: Norm,
    layers: Vec<Layer>,
    root: Vec<f32>,
    morpho: (Linear, Norm),
    upos: Linear,
    /// Por traço: a primeira previsão e a correção.
    feats: Vec<(Linear, Linear)>,
    refine: (Linear, Linear),
    arc_head: Mlp,
    arc_dep: Mlp,
    rel_head: Mlp,
    rel_dep: Mlp,
    arc: Tensor,
    rel: Tensor,
    lemmatizer: Lemmatizer,
}

impl Network {
    pub fn open(model: &std::path::Path, pieces: &std::path::Path) -> Result<Network, String> {
        let pack = Pack::open(model)?;
        let p = &pack;
        Ok(Network {
            pieces: SentencePieceProcessor::open(pieces)
                .map_err(|e| format!("{}: {e}", pieces.display()))?,
            positions: p.tensor("encoder.embeddings.position_embeddings.weight")?,
            token_type: p
                .tensor("encoder.embeddings.token_type_embeddings.weight")?
                .data,
            embed_norm: Norm::load(p, "encoder.embeddings.LayerNorm")?,
            layers: (0..LAYERS)
                .map(|i| Layer::load(p, i))
                .collect::<Result<_, _>>()?,
            root: p.tensor("root_embedding")?.data,
            morpho: (
                Linear::load(p, "morpho_head.backbone.1")?,
                Norm::load(p, "morpho_head.backbone.2")?,
            ),
            upos: Linear::load(p, "morpho_head.upos_head")?,
            feats: p
                .labels()
                .feats
                .iter()
                .map(|(cat, _)| {
                    Ok((
                        Linear::load(p, &format!("morpho_head.feat_heads.{cat}"))?,
                        Linear::load(p, &format!("morpho_head.feat_refine_heads.{cat}"))?,
                    ))
                })
                .collect::<Result<_, String>>()?,
            refine: (
                Linear::load(p, "morpho_head.feat_refine.0")?,
                Linear::load(p, "morpho_head.feat_refine.3")?,
            ),
            arc_head: Mlp::load(p, "arc_head_mlp")?,
            arc_dep: Mlp::load(p, "arc_dep_mlp")?,
            rel_head: Mlp::load(p, "rel_head_mlp")?,
            rel_dep: Mlp::load(p, "rel_dep_mlp")?,
            arc: p.tensor("dependency_head.arc_biaffine.weight")?,
            rel: p.tensor("dependency_head.rel_biaffine.weight")?,
            lemmatizer: Lemmatizer::load(p)?,
            pack,
        })
    }

    /// Os pedaços do vocabulário de uma palavra.
    fn ids(&self, word: &str) -> Result<Vec<usize>, String> {
        let ids: Vec<usize> = self
            .pieces
            .encode(word)
            .map_err(|e| e.to_string())?
            .iter()
            // O XLM-R numera uma posição adiante do SentencePiece.
            .map(|p| if p.id == 0 { UNK } else { p.id as usize + 1 })
            .collect();
        Ok(if ids.is_empty() { vec![UNK] } else { ids })
    }

    /// Representação de cada palavra (a do primeiro pedaço dela).
    fn encode(&self, words: &[&str]) -> Result<Vec<f32>, String> {
        let mut ids = vec![BOS];
        let mut starts = Vec::with_capacity(words.len());
        for word in words {
            starts.push(ids.len());
            ids.extend(self.ids(word)?);
        }
        ids.push(EOS);
        if ids.len() > MAX_PIECES {
            return Err("a frase é longa demais para analisar".into());
        }
        let mut x = Vec::with_capacity(ids.len() * HIDDEN);
        for (i, id) in ids.iter().enumerate() {
            let mut row = self.pack.row(WORDS, *id)?;
            add(
                &mut row,
                &self.positions.data[(i + 2) * HIDDEN..(i + 3) * HIDDEN],
            );
            add(&mut row, &self.token_type);
            x.extend(row);
        }
        self.embed_norm.run(&mut x);
        for layer in &self.layers {
            x = layer.run(x);
        }
        Ok(starts
            .iter()
            .flat_map(|s| &x[s * HIDDEN..(s + 1) * HIDDEN])
            .copied()
            .collect())
    }

    /// Quantos pedaços a frase ocupa, para dividir as longas demais.
    pub fn fits(&self, words: &[&str]) -> Result<bool, String> {
        let mut total = 2;
        for w in words {
            total += self.ids(w)?.len();
        }
        Ok(total <= MAX_PIECES)
    }

    /// Analisa uma frase já dividida em palavras.
    pub fn parse(&self, words: &[&str]) -> Result<Vec<Parsed>, String> {
        let n = words.len();
        if n == 0 {
            return Ok(Vec::new());
        }
        let labels = self.pack.labels();
        let x = self.encode(words)?;

        // Classe e traços.
        let mut mid = self.morpho.0.run(&x);
        self.morpho.1.run(&mut mid);
        gelu(&mut mid);
        let upos = self.upos.run(&mid);
        let mut feats: Vec<Vec<f32>> = self
            .feats
            .iter()
            .map(|(first, _)| first.run(&mid))
            .collect();
        let joined = |feats: &[Vec<f32>], i: usize| -> Vec<f32> {
            let row = |m: &[f32]| m[i * m.len() / n..(i + 1) * m.len() / n].to_vec();
            std::iter::once(row(&upos))
                .chain(feats.iter().map(|f| row(f)))
                .flatten()
                .collect()
        };
        let all: Vec<f32> = (0..n).flat_map(|i| joined(&feats, i)).collect();
        let mut refined = self.refine.0.run(&all);
        gelu(&mut refined);
        let mut refined = self.refine.1.run(&refined);
        gelu(&mut refined);
        for (f, (_, fix)) in feats.iter_mut().zip(&self.feats) {
            add(f, &fix.run(&refined));
        }

        // Dependências, com a raiz na posição 0.
        let with_root = [&self.root[..], &x].concat();
        let (m, a) = (n + 1, self.arc.shape[1]);
        let left = mul(&self.arc_dep.run(&with_root), &self.arc.data, m, a, a);
        let mut arcs = mul_t(&left, &self.arc_head.run(&with_root), m, a, m);
        for row in arcs.chunks_exact_mut(m) {
            softmax(row);
        }
        let heads = tree::decode(&arcs, m);
        let (rel_head, rel_dep) = (self.rel_head.run(&with_root), self.rel_dep.run(&with_root));
        let [rels, r, _] = self.rel.shape[..] else {
            return Err("matriz de funções inválida".into());
        };

        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let width = labels.upos.len();
            let mut p = upos[i * width..(i + 1) * width].to_vec();
            softmax(&mut p);
            let class = argmax(&p);
            let name = &labels.upos[class];

            let picked: Vec<usize> = feats
                .iter()
                .zip(&labels.feats)
                .map(|(f, (_, values))| argmax(&f[i * values.len()..(i + 1) * values.len()]))
                .collect();
            let picked = nearest_valid(picked, labels.valid_feats.get(name));
            let named = picked
                .iter()
                .zip(&labels.feats)
                // 0 e 1 são "não se aplica" e "desconhecido".
                .filter(|(v, _)| **v > 1)
                .map(|(v, (cat, values))| (cat.clone(), values[*v].clone()))
                .collect();

            let head = heads[i + 1];
            let dep = &rel_dep[(i + 1) * r..(i + 2) * r];
            let gov = &rel_head[head * r..(head + 1) * r];
            let mut scores: Vec<f32> = (0..rels)
                .map(|k| {
                    let w = &self.rel.data[k * r * r..(k + 1) * r * r];
                    dep.iter()
                        .zip(w.chunks_exact(r))
                        .map(|(d, row)| d * row.iter().zip(gov).map(|(a, b)| a * b).sum::<f32>())
                        .sum()
                })
                .collect();
            softmax(&mut scores);
            let rel = argmax(&scores);

            let lemma = self
                .lemmatizer
                .run(
                    labels,
                    words[i],
                    &x[i * HIDDEN..(i + 1) * HIDDEN],
                    &joined(&feats, i),
                )
                .unwrap_or_else(|| words[i].to_lowercase());
            out.push(Parsed {
                upos: name.clone(),
                feats: named,
                lemma,
                head: head.checked_sub(1),
                deprel: labels.deprels[rel].clone(),
                upos_confidence: p[class],
                deprel_confidence: arcs[(i + 1) * m + head] * scores[rel],
            });
        }
        Ok(out)
    }
}

/// A combinação de traços vista no treino mais parecida com a prevista.
fn nearest_valid(picked: Vec<usize>, valid: Option<&Vec<Vec<usize>>>) -> Vec<usize> {
    let distance = |v: &Vec<usize>| v.iter().zip(&picked).filter(|(a, b)| a != b).count();
    match valid.and_then(|list| list.iter().min_by_key(|v| distance(v))) {
        Some(best) => best.clone(),
        None => picked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiplies_matrices() {
        let a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]; // 2 × 3
        let b = [1.0, 0.0, 0.0, 1.0, 1.0, 1.0]; // 3 × 2
        assert_eq!(mul(&a, &b, 2, 3, 2), [4.0, 5.0, 10.0, 11.0]);
        let bt = [1.0, 0.0, 1.0, 0.0, 1.0, 1.0]; // 2 × 3
        assert_eq!(mul_t(&a, &bt, 2, 3, 2), [4.0, 5.0, 10.0, 11.0]);
    }

    #[test]
    fn activations() {
        let mut v = [0.0, 1.0, -1.0, 3.0];
        gelu(&mut v);
        for (got, want) in v.iter().zip([0.0, 0.841_345, -0.158_655, 2.995_95]) {
            assert!((got - want).abs() < 1e-5, "{got} ≠ {want}");
        }
        let mut s = [1.0, 1.0, 1.0, 1.0];
        softmax(&mut s);
        assert_eq!(s, [0.25; 4]);
    }

    #[test]
    fn dilated_convolution() {
        // Um canal, filtro [1, 10, 100], passo 2: vizinhos a duas posições.
        let conv = Conv {
            w: Tensor {
                shape: vec![1, 1, 3],
                data: vec![1.0, 10.0, 100.0],
            },
            b: vec![0.5],
            dilation: 2,
        };
        assert_eq!(conv.run(&[1.0, 2.0, 3.0]), [310.5, 20.5, 31.5]);
    }

    #[test]
    fn picks_nearest_valid_features() {
        let valid = vec![vec![0, 2, 3], vec![2, 2, 2]];
        assert_eq!(nearest_valid(vec![0, 2, 2], Some(&valid)), [0, 2, 3]);
        assert_eq!(nearest_valid(vec![9, 9, 9], None), [9, 9, 9]);
    }
}
