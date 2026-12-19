//! Detecção de idioma frase por frase, para o corretor não apontar erros de
//! inglês num texto em português (e vice-versa).
//!
//! Usa o [Lingua](https://github.com/pemistahl/lingua-rs) (Apache 2.0), que
//! roda offline com modelos embutidos no executável e acerta bem mais que os
//! detectores comuns em textos curtos. O texto é dividido em frases
//! ([`sentences`]) e cada frase recebe um idioma ([`Detector::spans`]):
//!
//! - frases com palavras suficientes e um idioma claro: [`Basis::Detected`];
//! - frases curtas ou ambíguas ("Ok!", "Valeu") herdam o idioma das frases
//!   vizinhas ([`Basis::Context`]), a não ser que o próprio detector tenha
//!   certeza de que são de outro idioma;
//! - sem vizinhas para dar o contexto, a frase fica sem idioma e o corretor
//!   não aponta nada nela ([`Basis::TooShort`], [`Basis::Uncertain`]), a não
//!   ser que [`Options::guess_when_alone`] peça um palpite.
//!
//! [`runs`] junta as frases seguidas do mesmo idioma, para o corretor
//! verificar cada trecho de uma vez (as regras do LanguageTool olham a frase
//! anterior em alguns casos).

mod sentences;

pub use sentences::{Sentence, sentences, word_count};
use serde::{Deserialize, Serialize};

/// Idiomas que o detector conhece (os que o LanguageTool corrige bem).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Pt,
    En,
    Es,
    Fr,
    De,
    It,
}

impl Lang {
    pub const ALL: [Lang; 6] = [Lang::Pt, Lang::En, Lang::Es, Lang::Fr, Lang::De, Lang::It];

    /// Idiomas ligados por padrão.
    pub const DEFAULT: [Lang; 2] = [Lang::Pt, Lang::En];

    /// Código ISO 639-1 ("pt").
    pub fn code(self) -> &'static str {
        match self {
            Lang::Pt => "pt",
            Lang::En => "en",
            Lang::Es => "es",
            Lang::Fr => "fr",
            Lang::De => "de",
            Lang::It => "it",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        let code = code.trim();
        // Aceita também variantes ("pt-BR", "en_US").
        let base = code.split(['-', '_']).next().unwrap_or(code);
        Lang::ALL
            .into_iter()
            .find(|l| l.code().eq_ignore_ascii_case(base))
    }

    /// Nome em português, para a interface.
    pub fn name_pt(self) -> &'static str {
        match self {
            Lang::Pt => "Português",
            Lang::En => "Inglês",
            Lang::Es => "Espanhol",
            Lang::Fr => "Francês",
            Lang::De => "Alemão",
            Lang::It => "Italiano",
        }
    }

    fn lingua(self) -> lingua::Language {
        use lingua::Language as L;
        match self {
            Lang::Pt => L::Portuguese,
            Lang::En => L::English,
            Lang::Es => L::Spanish,
            Lang::Fr => L::French,
            Lang::De => L::German,
            Lang::It => L::Italian,
        }
    }

    fn from_lingua(language: lingua::Language) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.lingua() == language)
    }
}

/// Limites da detecção.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// Palavras mínimas para uma frase ter o idioma detectado por si só.
    pub min_words: usize,
    /// Letras mínimas, pelo mesmo motivo ("ok blz vlw" tem três palavras,
    /// mas é curta demais).
    pub min_letters: usize,
    /// Confiança mínima (0 a 1) do idioma mais provável.
    pub min_confidence: f64,
    /// Uma frase curta (de duas palavras ou mais) não herda o idioma das
    /// vizinhas quando o detector tem pelo menos esta confiança de que ela é
    /// de outro idioma ("See you!" num texto em português). Com uma palavra
    /// só, o detector erra muito ("Ok"), e a palavra estrangeira é conferida
    /// no dicionário do outro idioma.
    pub override_confidence: f64,
    /// Sem frases vizinhas para dar o contexto (o texto é uma frase curta só),
    /// usa o idioma mais provável em vez de não verificar. Ligado nas
    /// verificações pedidas pelo usuário (aba Corrigir, atalho); desligado
    /// no corretor que acompanha a digitação.
    pub guess_when_alone: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            min_words: 3,
            min_letters: 12,
            min_confidence: 0.7,
            override_confidence: 0.9,
            guess_when_alone: false,
        }
    }
}

/// Por que uma frase ficou com (ou sem) idioma.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    /// Só um idioma ligado: nada a detectar.
    Only,
    /// Detectado na própria frase.
    Detected,
    /// Frase curta ou ambígua: idioma das frases vizinhas.
    Context,
    /// Frase curta sem contexto: o idioma mais provável (só com
    /// [`Options::guess_when_alone`]).
    Guess,
    /// Curta demais para saber o idioma: não é verificada.
    TooShort,
    /// Longa, mas sem um idioma claro (mistura de idiomas): não é verificada.
    Uncertain,
}

/// Uma frase com o idioma decidido.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Span {
    /// Início, em unidades UTF-16.
    pub offset: usize,
    /// Tamanho, em unidades UTF-16.
    pub length: usize,
    /// `None`: a frase não é verificada.
    pub language: Option<Lang>,
    pub basis: Basis,
    /// Confiança do detector no idioma mais provável da frase (0 a 1).
    pub confidence: f64,
    pub words: usize,
}

/// Trecho seguido no mesmo idioma, para verificar de uma vez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Run {
    pub offset: usize,
    pub length: usize,
    pub language: Lang,
}

/// Detector para um conjunto de idiomas. Montar é barato; os modelos de
/// cada idioma são carregados no primeiro uso (algumas dezenas de MB) e
/// ficam na memória enquanto houver um detector.
pub struct Detector {
    languages: Vec<Lang>,
    inner: Option<lingua::LanguageDetector>,
}

impl Detector {
    /// Os idiomas como o detector guarda: em ordem e sem repetir; nenhum
    /// vira [`Lang::DEFAULT`].
    pub fn normalize(languages: &[Lang]) -> Vec<Lang> {
        let mut languages: Vec<Lang> = if languages.is_empty() {
            Lang::DEFAULT.to_vec()
        } else {
            languages.to_vec()
        };
        languages.sort();
        languages.dedup();
        languages
    }

    pub fn new(languages: &[Lang]) -> Detector {
        let languages = Detector::normalize(languages);
        let inner = (languages.len() > 1).then(|| {
            let list: Vec<_> = languages.iter().map(|l| l.lingua()).collect();
            lingua::LanguageDetectorBuilder::from_languages(&list).build()
        });
        Detector { languages, inner }
    }

    pub fn languages(&self) -> &[Lang] {
        &self.languages
    }

    /// Idiomas e confiança (0 a 1, somam 1), do mais provável ao menos.
    /// Texto sem letras: todos com 0.
    pub fn confidences(&self, text: &str) -> Vec<(Lang, f64)> {
        match &self.inner {
            None => vec![(self.languages[0], 1.0)],
            Some(d) => d
                .compute_language_confidence_values(text)
                .into_iter()
                .filter_map(|(l, c)| Lang::from_lingua(l).map(|l| (l, c)))
                .collect(),
        }
    }

    /// Idioma mais provável e a confiança; `None` sem letras.
    pub fn best(&self, text: &str) -> Option<(Lang, f64)> {
        self.confidences(text)
            .into_iter()
            .next()
            .filter(|(_, c)| *c > 0.0)
    }

    /// Divide o texto em frases e decide o idioma de cada uma.
    pub fn spans(&self, text: &str, options: &Options) -> Vec<Span> {
        let sentences = sentences(text);
        if self.inner.is_none() {
            let only = self.languages[0];
            return sentences
                .into_iter()
                .map(|s| Span {
                    offset: s.offset,
                    length: s.length,
                    language: Some(only),
                    basis: Basis::Only,
                    confidence: 1.0,
                    words: word_count(&s.text),
                })
                .collect();
        }
        let mut spans: Vec<Span> = sentences
            .iter()
            .map(|s| {
                let words = word_count(&s.text);
                let long = words >= options.min_words
                    && s.text.chars().filter(|c| c.is_alphabetic()).count() >= options.min_letters;
                let best = if words > 0 { self.best(&s.text) } else { None };
                let confidence = best.map_or(0.0, |(_, c)| c);
                let (language, basis) = match best {
                    Some((lang, c)) if long && c >= options.min_confidence => {
                        (Some(lang), Basis::Detected)
                    }
                    _ if long => (None, Basis::Uncertain),
                    _ => (None, Basis::TooShort),
                };
                Span {
                    offset: s.offset,
                    length: s.length,
                    language,
                    basis,
                    confidence,
                    words,
                }
            })
            .collect();
        // Idioma do texto todo, para quando nenhuma frase foi detectada
        // sozinha (várias frases curtas no mesmo idioma).
        let whole = if spans.iter().any(|s| s.basis == Basis::Detected) {
            None
        } else {
            let words: usize = spans.iter().map(|s| s.words).sum();
            let letters = text.chars().filter(|c| c.is_alphabetic()).count();
            self.best(text)
                .filter(|(_, c)| {
                    words >= options.min_words
                        && letters >= options.min_letters
                        && *c >= options.min_confidence
                })
                .map(|(l, _)| l)
        };
        let detected: Vec<(usize, Lang)> = spans
            .iter()
            .enumerate()
            .filter(|(_, s)| s.basis == Basis::Detected)
            .filter_map(|(i, s)| s.language.map(|l| (i, l)))
            .collect();
        for (i, (span, sentence)) in spans.iter_mut().zip(&sentences).enumerate() {
            if span.basis == Basis::Detected || span.words == 0 {
                continue;
            }
            let own = self.best(&sentence.text);
            let context = whole.or_else(|| neighbor_language(&detected, i, own.map(|(l, _)| l)));
            match (context, own) {
                (Some(ctx), Some((lang, c)))
                    if lang != ctx && span.words >= 2 && c >= options.override_confidence =>
                {
                    // Certeza de que é outro idioma, mas curta demais para
                    // confiar: melhor não apontar nada.
                }
                (Some(ctx), _) => {
                    span.language = Some(ctx);
                    span.basis = Basis::Context;
                }
                (None, Some((lang, _))) if options.guess_when_alone && detected.is_empty() => {
                    span.language = Some(lang);
                    span.basis = Basis::Guess;
                }
                _ => {}
            }
        }
        spans
    }
}

/// Idioma das frases detectadas mais próximas, antes e depois da frase `i`.
/// Se as duas discordam, vale a que concorda com o palpite da própria frase;
/// sem palpite, nenhuma.
fn neighbor_language(detected: &[(usize, Lang)], i: usize, own: Option<Lang>) -> Option<Lang> {
    let before = detected.iter().rev().find(|(j, _)| *j < i).map(|(_, l)| *l);
    let after = detected.iter().find(|(j, _)| *j > i).map(|(_, l)| *l);
    match (before, after) {
        (Some(a), Some(b)) if a == b => Some(a),
        (Some(a), Some(b)) => own.filter(|o| *o == a || *o == b),
        (a, b) => a.or(b),
    }
}

/// Junta as frases seguidas do mesmo idioma. Frases sem idioma separam os
/// trechos (e ficam de fora).
pub fn runs(spans: &[Span]) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let mut open = false;
    for span in spans {
        match span.language {
            Some(lang) => {
                if open
                    && let Some(last) = out.last_mut()
                    && last.language == lang
                {
                    last.length = span.offset + span.length - last.offset;
                } else {
                    out.push(Run {
                        offset: span.offset,
                        length: span.length,
                        language: lang,
                    });
                }
                open = true;
            }
            None => open = span.words == 0 && open,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detector() -> Detector {
        Detector::new(&[Lang::Pt, Lang::En])
    }

    fn summary(text: &str, options: &Options) -> Vec<(String, Option<Lang>, Basis)> {
        let units: Vec<u16> = text.encode_utf16().collect();
        detector()
            .spans(text, options)
            .into_iter()
            .map(|s| {
                (
                    String::from_utf16(&units[s.offset..s.offset + s.length]).unwrap(),
                    s.language,
                    s.basis,
                )
            })
            .collect()
    }

    #[test]
    fn codes_and_variants() {
        assert_eq!(Lang::from_code("pt-BR"), Some(Lang::Pt));
        assert_eq!(Lang::from_code("EN_us"), Some(Lang::En));
        assert_eq!(Lang::from_code("de"), Some(Lang::De));
        assert_eq!(Lang::from_code("ru"), None);
        assert_eq!(serde_json::to_string(&Lang::Pt).unwrap(), r#""pt""#);
        assert_eq!(
            serde_json::to_string(&Basis::TooShort).unwrap(),
            r#""too_short""#
        );
    }

    #[test]
    fn detects_each_sentence() {
        let text = "Ontem eu fui ao mercado com a minha mãe. I really enjoyed the movie we watched last night. Amanhã vamos viajar para a praia.";
        let got = summary(text, &Options::default());
        let langs: Vec<_> = got.iter().map(|(_, l, b)| (*l, *b)).collect();
        assert_eq!(
            langs,
            [
                (Some(Lang::Pt), Basis::Detected),
                (Some(Lang::En), Basis::Detected),
                (Some(Lang::Pt), Basis::Detected),
            ]
        );
    }

    #[test]
    fn short_sentences_take_the_context() {
        let text = "Valeu! Eu vou chegar um pouco atrasado na reunião de hoje. Ok?";
        let got = summary(text, &Options::default());
        assert_eq!(got.len(), 3);
        assert!(got.iter().all(|(_, l, _)| *l == Some(Lang::Pt)), "{got:?}");
        assert_eq!(got[0].2, Basis::Context);
        assert_eq!(got[2].2, Basis::Context);
    }

    #[test]
    fn short_sentence_clearly_in_another_language_is_skipped() {
        let text = "Eu vou chegar um pouco atrasado na reunião de hoje. See you!";
        let got = summary(text, &Options::default());
        assert_eq!(got[1], ("See you!".to_string(), None, Basis::TooShort));
    }

    #[test]
    fn short_text_alone_is_not_checked_unless_asked() {
        let got = summary("Eu foi", &Options::default());
        assert_eq!(got, [("Eu foi".to_string(), None, Basis::TooShort)]);
        let options = Options {
            guess_when_alone: true,
            ..Options::default()
        };
        let got = summary("Eu foi", &options);
        assert_eq!(got[0].2, Basis::Guess);
        assert!(got[0].1.is_some());
    }

    #[test]
    fn several_short_sentences_use_the_whole_text() {
        let got = summary("Bom dia! Tudo bem? Até já!", &Options::default());
        assert!(
            got.iter()
                .all(|(_, l, b)| *l == Some(Lang::Pt) && *b == Basis::Context),
            "{got:?}"
        );
    }

    #[test]
    fn one_language_needs_no_detection() {
        let d = Detector::new(&[Lang::Pt]);
        let spans = d.spans("Ok. I am here.", &Options::default());
        assert!(
            spans
                .iter()
                .all(|s| s.language == Some(Lang::Pt) && s.basis == Basis::Only)
        );
    }

    #[test]
    fn runs_merge_sentences_of_the_same_language() {
        let span = |offset, length, language, words| Span {
            offset,
            length,
            language,
            basis: Basis::Detected,
            confidence: 1.0,
            words,
        };
        let spans = [
            span(0, 5, Some(Lang::Pt), 2),
            span(6, 5, Some(Lang::Pt), 2),
            span(12, 3, None, 0), // só emoji/números: não separa
            span(16, 5, Some(Lang::Pt), 2),
            span(22, 5, Some(Lang::En), 2),
            span(28, 5, None, 1), // sem idioma: separa
            span(34, 5, Some(Lang::En), 2),
        ];
        let got: Vec<_> = runs(&spans)
            .into_iter()
            .map(|r| (r.offset, r.length, r.language))
            .collect();
        assert_eq!(
            got,
            [(0, 21, Lang::Pt), (22, 5, Lang::En), (34, 5, Lang::En)]
        );
    }

    #[test]
    fn neighbors_that_disagree_follow_the_sentence() {
        let detected = [(0, Lang::Pt), (2, Lang::En)];
        assert_eq!(
            neighbor_language(&detected, 1, Some(Lang::En)),
            Some(Lang::En)
        );
        assert_eq!(neighbor_language(&detected, 1, Some(Lang::Es)), None);
        assert_eq!(neighbor_language(&detected, 1, None), None);
        assert_eq!(neighbor_language(&detected, 3, None), Some(Lang::En));
        assert_eq!(neighbor_language(&[], 0, Some(Lang::Pt)), None);
    }
}
