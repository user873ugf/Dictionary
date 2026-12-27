//! Da análise do modelo (Universal Dependencies) para a gramática que se
//! estuda no Brasil: classes de palavras, termos da oração e orações.
//!
//! O modelo liga cada palavra a outra; a gramática escolar fala de termos
//! inteiros ("O menino" é o sujeito, "menino" é o núcleo). Aqui cada
//! palavra ganha a função dela e o termo de que faz parte.

use serde::{Deserialize, Serialize};

use crate::lexicon as lex;
use crate::net::Parsed;
use crate::{Analysis, Lang};

/// Abaixo disto, a palavra leva o aviso de dúvida. Nos textos de teste, são
/// 4% a 6% das palavras, e perto de metade delas estava mesmo errada.
pub const SURE: f32 = 0.95;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Noun,
    Article,
    Adjective,
    Numeral,
    Pronoun,
    Verb,
    Adverb,
    Preposition,
    Conjunction,
    Interjection,
    /// Partículas do inglês ("to", "'s").
    Particle,
    Punctuation,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Function {
    Subject,
    Verb,
    LinkingVerb,
    AuxiliaryVerb,
    DirectObject,
    IndirectObject,
    SubjectPredicative,
    ObjectPredicative,
    AgentOfPassive,
    NominalComplement,
    AdnominalAdjunct,
    AdverbialAdjunct,
    Appositive,
    Vocative,
    Connective,
    /// O "se" e outros pronomes que acompanham o verbo.
    VerbPronoun,
    /// Parte de um nome ou de uma locução.
    Expression,
    Punctuation,
    Other,
}

/// Uma palavra explicada.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Word {
    /// Como aparece no texto ("da"), ou a parte dela ("de").
    pub form: String,
    pub lemma: String,
    /// Posição na frase, em unidades UTF-16. As duas partes de uma contração
    /// têm a mesma.
    pub offset: usize,
    pub length: usize,
    pub class: Class,
    /// "Pronome pessoal do caso reto".
    pub class_name: String,
    pub function: Function,
    /// "Sujeito paciente".
    pub function_name: String,
    /// Gênero, número, tempo...: nome e valor.
    pub details: Vec<(String, String)>,
    /// O que esta palavra faz nesta frase.
    pub notes: Vec<String>,
    pub class_doubt: bool,
    /// Por que a função pode estar errada.
    pub function_doubt: Option<String>,
    /// A pessoa escolheu a classe ou a função no lugar do analisador.
    pub class_corrected: bool,
    pub function_corrected: bool,
    /// Palavra de que esta depende.
    pub head: Option<usize>,
    /// Termo de que faz parte, em [`Sentence::terms`].
    pub term: Option<usize>,
}

/// Um termo da oração: "O menino", sujeito.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Term {
    pub function: Function,
    pub name: String,
    pub words: Vec<usize>,
    pub core: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sentence {
    pub words: Vec<Word>,
    pub terms: Vec<Term>,
}

struct Tree<'a> {
    parsed: &'a [Parsed],
    forms: Vec<&'a str>,
    /// Trecho de cada palavra na frase; as partes de "da" têm o mesmo.
    spans: Vec<&'a str>,
    lang: Lang,
}

fn feat<'a>(p: &'a Parsed, name: &str) -> &'a str {
    p.feats
        .iter()
        .find(|(k, _)| k == name)
        .map_or("", |(_, v)| v)
}

impl Class {
    /// Nome geral, usado quando a pessoa corrige a classe à mão.
    pub fn label(self) -> &'static str {
        match self {
            Class::Noun => "Substantivo",
            Class::Article => "Artigo",
            Class::Adjective => "Adjetivo",
            Class::Numeral => "Numeral",
            Class::Pronoun => "Pronome",
            Class::Verb => "Verbo",
            Class::Adverb => "Advérbio",
            Class::Preposition => "Preposição",
            Class::Conjunction => "Conjunção",
            Class::Interjection => "Interjeição",
            Class::Particle => "Partícula",
            Class::Punctuation => "Pontuação",
            Class::Other => "Outra",
        }
    }
}

impl Function {
    /// Nome geral, usado quando a pessoa corrige a função à mão.
    pub fn label(self) -> &'static str {
        match self {
            Function::Subject => "Sujeito",
            Function::Verb => "Verbo",
            Function::LinkingVerb => "Verbo de ligação",
            Function::AuxiliaryVerb => "Verbo auxiliar",
            Function::DirectObject => "Objeto direto",
            Function::IndirectObject => "Objeto indireto",
            Function::SubjectPredicative => "Predicativo do sujeito",
            Function::ObjectPredicative => "Predicativo do objeto",
            Function::AgentOfPassive => "Agente da passiva",
            Function::NominalComplement => "Complemento nominal",
            Function::AdnominalAdjunct => "Adjunto adnominal",
            Function::AdverbialAdjunct => "Adjunto adverbial",
            Function::Appositive => "Aposto",
            Function::Vocative => "Vocativo",
            Function::Connective => "Conectivo",
            Function::VerbPronoun => "Pronome ligado ao verbo",
            Function::Expression => "Parte da expressão",
            Function::Punctuation => "Pontuação",
            Function::Other => "Outra",
        }
    }
}

impl Sentence {
    /// Troca a classe ou a função de uma palavra pela que a pessoa escolheu.
    /// Se ela é o núcleo de um termo, o termo muda junto.
    pub fn correct(&mut self, word: usize, class: Option<Class>, function: Option<Function>) {
        let Some(w) = self.words.get_mut(word) else {
            return;
        };
        if let Some(class) = class {
            w.class = class;
            w.class_name = class.label().into();
            w.class_doubt = false;
            w.class_corrected = true;
            // Gênero, tempo etc. eram da classe antiga.
            w.details.clear();
        }
        if let Some(function) = function {
            w.function = function;
            w.function_name = function.label().into();
            w.function_doubt = None;
            w.function_corrected = true;
            w.notes.clear();
            for term in self.terms.iter_mut().filter(|t| t.core == word) {
                term.function = function;
                term.name = function.label().into();
            }
        }
    }
}

/// A função e o que se diz dela.
struct Role {
    function: Function,
    name: String,
    note: Option<String>,
    doubt: Option<String>,
}

fn role(function: Function, name: impl Into<String>) -> Role {
    Role {
        function,
        name: name.into(),
        note: None,
        doubt: None,
    }
}

impl Role {
    fn note(mut self, text: impl Into<String>) -> Role {
        self.note = Some(text.into());
        self
    }

    fn doubt(mut self, text: impl Into<String>) -> Role {
        self.doubt = Some(text.into());
        self
    }
}

impl<'a> Tree<'a> {
    fn children(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        (0..self.parsed.len()).filter(move |c| self.parsed[*c].head == Some(i))
    }

    fn child(&self, i: usize, rels: &[&str]) -> Option<usize> {
        self.children(i)
            .find(|c| rels.contains(&self.parsed[*c].deprel.as_str()))
    }

    fn base(&self, i: usize) -> &str {
        self.parsed[i].deprel.split(':').next().unwrap_or_default()
    }

    fn is_verb(&self, i: usize) -> bool {
        self.parsed[i].upos == "VERB"
    }

    fn lemma(&self, i: usize) -> String {
        self.parsed[i].lemma.to_lowercase()
    }

    /// A preposição que abre o termo ("de", "para").
    fn preposition(&self, i: usize) -> Option<String> {
        self.child(i, &["case"]).map(|c| self.lemma(c))
    }

    fn quote(&self, i: usize) -> String {
        format!("“{}”", self.forms[i])
    }

    /// "Verbo de ligação" + predicativo: "ficou triste".
    fn links(&self, verb: usize) -> bool {
        lex::is_linking(&self.lemma(verb), self.lang)
            && self
                .child(verb, &["xcomp"])
                .is_some_and(|x| !self.is_verb(x) && self.child(verb, &["obj"]).is_none())
    }

    /// O verbo principal, se `verb` abre uma locução ("deve sair").
    fn main_verb(&self, verb: usize) -> Option<usize> {
        let x = self.child(verb, &["xcomp"])?;
        (self.is_verb(x)
            && lex::is_semi_auxiliary(&self.lemma(verb), self.lang)
            && self.child(verb, &["obj"]).is_none())
        .then_some(x)
    }

    /// "se" que faz a passiva ou esconde o sujeito.
    fn impersonal_se(&self, verb: usize) -> Option<usize> {
        self.child(verb, &["expl:impers", "expl:pass"])
    }

    fn role(&self, i: usize, depth: usize) -> Role {
        use Function as F;
        let p = &self.parsed[i];
        let head = p.head;
        let on = head.map(|h| self.quote(h)).unwrap_or_default();
        let rel = p.deprel.as_str();
        match self.base(i) {
            "punct" => return role(F::Punctuation, "Pontuação"),
            "case" => {
                return role(F::Connective, "Conectivo")
                    .note(format!("Liga {on} ao resto da frase."));
            }
            "mark" => {
                return role(F::Connective, "Conectivo").note(format!("Abre a oração de {on}."));
            }
            "cc" => {
                return role(F::Connective, "Conectivo")
                    .note(format!("Junta {on} ao que veio antes."));
            }
            "cop" => {
                return role(F::LinkingVerb, "Verbo de ligação")
                    .note(format!("Liga o sujeito à característica {on}."));
            }
            "aux" if rel == "aux:pass" => {
                return role(F::AuxiliaryVerb, "Verbo auxiliar da voz passiva")
                    .note(format!("Forma a voz passiva com {on}."));
            }
            "aux" => {
                return role(F::AuxiliaryVerb, "Verbo auxiliar")
                    .note(format!("Forma uma locução verbal com {on}."));
            }
            "det" | "amod" | "nummod" => return self.adnominal(i, &on),
            "flat" | "fixed" | "goeswith" => {
                return role(F::Expression, "Parte da expressão")
                    .note(format!("Forma uma expressão só com {on}."));
            }
            "compound" if rel == "compound:prt" => {
                return role(F::Expression, "Partícula do phrasal verb")
                    .note(format!("Junto com {on} forma um verbo de sentido próprio."));
            }
            "compound" => return self.adnominal(i, &on),
            "expl" => return self.expletive(i),
            "vocative" => {
                return role(F::Vocative, "Vocativo").note("Chama a pessoa com quem se fala.");
            }
            "appos" => {
                return role(F::Appositive, "Aposto").note(format!("Explica ou identifica {on}."));
            }
            "conj" if !self.is_verb(i) && self.child(i, &["cop"]).is_none() => {
                // Tem a mesma função do termo com que se junta.
                if let Some(h) = head.filter(|_| depth < 20) {
                    let mut same = self.role(h, depth + 1);
                    if !matches!(same.function, F::Verb | F::LinkingVerb | F::AuxiliaryVerb) {
                        same.note = Some(format!("Vem somado a {on}, com a mesma função."));
                        return same;
                    }
                }
            }
            "discourse" => {
                return role(F::Other, "Palavra de realce")
                    .note("Dá ênfase ou marca a conversa; não tem função sintática.");
            }
            "advmod" => return self.adverbial(i, None, &on),
            "obl" | "nmod" | "iobj" | "obj" | "nsubj" => return self.nominal(i, &on),
            "xcomp" if !self.is_verb(i) || feat(p, "VerbForm") == "Part" => {
                let object = head.and_then(|h| self.child(h, &["obj"]));
                return match object {
                    Some(o) => role(F::ObjectPredicative, "Predicativo do objeto").note(format!(
                        "Diz como é ou como ficou {}, segundo {on}.",
                        self.quote(o)
                    )),
                    None => role(F::SubjectPredicative, "Predicativo do sujeito")
                        .note(format!("Característica do sujeito, ligada por {on}.")),
                };
            }
            _ => {}
        }

        // Daqui em diante, `i` é o centro de uma oração.
        let clause = self.clause(i);
        let role = if self.is_verb(i) {
            self.verb(i)
        } else if self.child(i, &["cop"]).is_some() {
            role(F::SubjectPredicative, "Predicativo do sujeito")
                .note("Característica do sujeito, ligada pelo verbo de ligação.")
        } else if rel == "root" {
            role(F::Other, "Núcleo da frase nominal")
                .note("A frase não tem verbo: esta é a palavra principal.")
        } else if matches!(self.base(i), "csubj" | "ccomp" | "advcl" | "acl" | "conj") {
            role(F::Other, "Núcleo da oração sem verbo")
        } else {
            role(F::Other, "Termo solto").doubt("O analisador não achou uma função clara.")
        };
        match (clause, role.note.clone()) {
            (Some(c), Some(n)) => role.note(format!("{c} {n}")),
            (Some(c), None) => role.note(c),
            _ => role,
        }
    }

    fn adnominal(&self, i: usize, on: &str) -> Role {
        let p = &self.parsed[i];
        // "muito mais", "os dois": acompanha algo que não é nome.
        let what = match p.upos.as_str() {
            "DET" if feat(p, "PronType") == "Art" => "Artigo que acompanha",
            "NUM" => "Diz a quantidade de",
            "ADJ" => "Caracteriza",
            _ => "Determina ou caracteriza",
        };
        role(Function::AdnominalAdjunct, "Adjunto adnominal").note(format!("{what} {on}."))
    }

    fn expletive(&self, i: usize) -> Role {
        use Function as F;
        let p = &self.parsed[i];
        let Some(verb) = p.head else {
            return role(F::Other, "Expletivo");
        };
        if self.lang == Lang::En {
            return role(F::Other, "Expletivo").note(
                "Ocupa o lugar do sujeito, mas não quer dizer nada; o sujeito de verdade vem depois do verbo.",
            );
        }
        if matches!(p.deprel.as_str(), "expl:impers" | "expl:pass") {
            return if self.child(verb, &["obj", "nsubj", "nsubj:pass"]).is_some() {
                role(F::VerbPronoun, "Partícula apassivadora").note(format!(
                    "Põe {} na voz passiva: o termo depois dele é o sujeito.",
                    self.quote(verb)
                ))
            } else {
                role(F::VerbPronoun, "Índice de indeterminação do sujeito")
                    .note("Indica que não se sabe ou não se diz quem faz a ação.")
            };
        }
        role(F::VerbPronoun, "Pronome ligado ao verbo").note(format!(
            "Acompanha {}: pode ser reflexivo (a ação volta para o sujeito) ou parte do próprio verbo.",
            self.quote(verb)
        ))
    }

    fn adverbial(&self, i: usize, prep: Option<&str>, on: &str) -> Role {
        let kind = lex::circumstance(self.forms[i], prep)
            .or_else(|| lex::circumstance(&self.parsed[i].lemma, prep));
        let name = match kind {
            Some(k) => format!("Adjunto adverbial de {k}"),
            None => "Adjunto adverbial".into(),
        };
        role(Function::AdverbialAdjunct, name).note(format!("Dá uma circunstância de {on}."))
    }

    /// Sujeito, objetos e termos com preposição.
    fn nominal(&self, i: usize, on: &str) -> Role {
        use Function as F;
        let p = &self.parsed[i];
        let Some(h) = p.head else {
            return role(F::Other, "Termo solto");
        };
        let prep = self.preposition(i);
        let case = prep.as_deref();
        match self.base(i) {
            "nsubj" if p.deprel == "nsubj:pass" => role(F::Subject, "Sujeito paciente")
                .note(format!("Recebe a ação de {on} (voz passiva).")),
            "nsubj" => role(F::Subject, "Sujeito").note(format!(
                "É de quem ou do que se fala; o verbo {} concorda com ele.",
                self.verb_quote(h)
            )),
            "obj" if self.impersonal_se(h).is_some() && case.is_none() => {
                role(F::Subject, "Sujeito paciente").note(format!(
                    "Com o “se”, {on} fica na voz passiva e este termo é o sujeito."
                ))
            }
            "obj" => match case {
                Some(prep) => role(F::DirectObject, "Objeto direto preposicionado").note(format!(
                    "Completa {on}; a preposição “{prep}” não é exigida pelo verbo."
                )),
                None => role(F::DirectObject, "Objeto direto")
                    .note(format!("Completa o sentido de {on}, sem preposição.")),
            },
            "iobj" => role(F::IndirectObject, "Objeto indireto")
                .note(format!("Diz a quem ou para quem se dirige {on}.")),
            "obl" if p.deprel == "obl:agent" => role(F::AgentOfPassive, "Agente da passiva")
                .note(format!("É quem faz a ação de {on} na voz passiva.")),
            // "O Brasil", "de manhã", "perto de casa".
            "obl" | "nmod"
                if matches!(self.parsed[h].upos.as_str(), "ADJ" | "ADV") && prep.is_some() =>
            {
                match lex::circumstance(&p.lemma, case) {
                    Some("tempo") => self.adverbial(i, case, on),
                    _ => role(F::NominalComplement, "Complemento nominal")
                        .note(format!("Completa o sentido de {on}, que não é verbo.")),
                }
            }
            "nmod" => self.noun_modifier(i, h, case, on),
            _ => self.oblique(i, h, case, on),
        }
    }

    fn noun_modifier(&self, _i: usize, h: usize, prep: Option<&str>, on: &str) -> Role {
        use Function as F;
        let noun = self.lemma(h);
        if self.lang == Lang::Pt
            && let Some(prep) = prep
        {
            if lex::noun_takes(&noun, prep) {
                return role(F::NominalComplement, "Complemento nominal")
                    .note(format!("Completa {on}, que pede a preposição “{prep}”."));
            }
            if prep == "de" && lex::is_action_noun(&noun) {
                return role(F::AdnominalAdjunct, "Adjunto adnominal")
                    .note(format!("Caracteriza {on}."))
                    .doubt(format!(
                        "Se este termo recebe a ação de {on}, é complemento nominal; se faz a ação ou é o dono, é adjunto adnominal."
                    ));
            }
        }
        role(F::AdnominalAdjunct, "Adjunto adnominal").note(format!("Caracteriza {on}."))
    }

    /// O modelo não separa objeto indireto de adjunto adverbial.
    fn oblique(&self, i: usize, h: usize, prep: Option<&str>, on: &str) -> Role {
        use Function as F;
        let word = self.lemma(i);
        let kind = lex::circumstance(&word, prep);
        let Some(prep) = prep else {
            return self.adverbial(i, None, on);
        };
        let has_object = self.child(h, &["obj"]).is_some();
        if kind != Some("tempo") && lex::takes_indirect(&self.lemma(h), prep, has_object, self.lang)
        {
            return role(F::IndirectObject, "Objeto indireto")
                .note(format!("Completa {on}, que pede a preposição “{prep}”."));
        }
        let adverbial = self.adverbial(i, Some(prep), on);
        let could_complete = match self.lang {
            Lang::En => matches!(prep, "to" | "of" | "for" | "on" | "about"),
            _ => matches!(prep, "a" | "de" | "com"),
        };
        if kind.is_none() && self.is_verb(h) && could_complete {
            adverbial.doubt(format!(
                "Se {on} exige a preposição “{prep}”, este termo é objeto indireto; se só acrescenta uma circunstância, é adjunto adverbial."
            ))
        } else {
            adverbial
        }
    }

    /// O verbo no centro de uma oração: transitividade e sujeito.
    fn verb(&self, i: usize) -> Role {
        use Function as F;
        if self.links(i) {
            return role(F::LinkingVerb, "Verbo de ligação").note(self.subject_note(i));
        }
        if let Some(main) = self.main_verb(i) {
            return role(F::AuxiliaryVerb, "Verbo auxiliar da locução").note(format!(
                "Forma uma locução verbal com {}. {}",
                self.quote(main),
                self.subject_note(i)
            ));
        }
        let mut direct = self.children(i).any(|c| {
            self.base(c) == "obj"
                || self.base(c) == "ccomp"
                || (self.base(c) == "xcomp" && self.is_verb(c))
        });
        let indirect = self
            .children(i)
            .filter(|c| matches!(self.base(*c), "obl" | "iobj"))
            .any(|c| self.nominal(c, "").function == F::IndirectObject);
        if self.child(i, &["aux:pass"]).is_some() || self.impersonal_se(i).is_some() {
            direct = direct || self.child(i, &["aux:pass"]).is_some();
        }
        let kind = match (direct, indirect) {
            (true, true) => "transitivo direto e indireto",
            (true, false) => "transitivo direto",
            (false, true) => "transitivo indireto",
            (false, false) => "intransitivo",
        };
        let governed = self.parsed[i]
            .head
            .filter(|h| self.base(i) == "xcomp" && self.main_verb(*h) == Some(i));
        let r = role(F::Verb, format!("Verbo {kind}"));
        match governed {
            Some(h) => r.note(format!("Verbo principal da locução com {}.", self.quote(h))),
            None => r.note(self.subject_note(i)),
        }
    }

    /// Quem é o sujeito do verbo, ou por que não aparece.
    fn subject_note(&self, i: usize) -> String {
        let subject = self
            .child(
                i,
                &["nsubj", "nsubj:pass", "nsubj:outer", "csubj", "csubj:pass"],
            )
            .or_else(|| self.impersonal_se(i).and_then(|_| self.child(i, &["obj"])));
        if let Some(s) = subject {
            let compound = self
                .children(s)
                .any(|c| self.base(c) == "conj" && !self.is_verb(s));
            let words = self.term_text(s);
            return if self.is_verb(s) {
                "O sujeito é uma oração.".into()
            } else if compound {
                format!("Sujeito composto: {words}.")
            } else {
                format!("Sujeito: {words}.")
            };
        }
        // A pessoa pode estar no auxiliar ("tínhamos saído").
        let finite = self
            .children(i)
            .filter(|c| self.base(*c) == "aux")
            .chain([i])
            .map(|c| &self.parsed[c])
            .find(|p| !feat(p, "Person").is_empty());
        let Some(p) = finite else {
            return String::new();
        };
        if self.lang == Lang::En {
            return if feat(p, "Mood") == "Imp" {
                "Sujeito oculto: you (é uma ordem ou um pedido).".into()
            } else {
                String::new()
            };
        }
        if self.impersonal_se(i).is_some() {
            return "Sujeito indeterminado, marcado pelo “se”.".into();
        }
        let object = self.child(i, &["obj"]).map(|o| self.lemma(o));
        if lex::is_impersonal(&self.lemma(i), object.as_deref()) {
            return "Oração sem sujeito: o verbo é impessoal.".into();
        }
        if matches!(self.parsed[i].deprel.as_str(), "conj" | "xcomp") {
            return String::new();
        }
        match (feat(p, "Person"), feat(p, "Number")) {
            ("1", "Sing") => "Sujeito oculto: eu.".into(),
            ("1", "Plur") => "Sujeito oculto: nós.".into(),
            ("2", "Sing") => "Sujeito oculto: tu.".into(),
            ("2", "Plur") => "Sujeito oculto: vós.".into(),
            ("3", "Plur") => {
                "Sem sujeito escrito: é oculto (eles, elas) se o texto já disse quem é, ou indeterminado se não disse.".into()
            }
            _ => "Sujeito oculto: ele, ela ou você, conforme o texto.".into(),
        }
    }

    /// O tipo da oração cujo centro é `i`, se for subordinada ou coordenada.
    fn clause(&self, i: usize) -> Option<String> {
        let mark = self.child(i, &["mark"]);
        let mark_word = mark.map(|m| self.lemma(m));
        let form = match feat(&self.parsed[i], "VerbForm") {
            _ if self
                .child(i, &["cop", "aux", "aux:pass"])
                .is_some_and(|c| feat(&self.parsed[c], "VerbForm") == "Fin") =>
            {
                None
            }
            "Inf" => Some("infinitivo"),
            "Ger" => Some("gerúndio"),
            "Part" => Some("particípio"),
            _ => None,
        };
        let reduced = form
            .map(|f| format!(", reduzida de {f}"))
            .unwrap_or_default();
        let on = self.parsed[i]
            .head
            .map(|h| self.quote(h))
            .unwrap_or_default();
        Some(match self.base(i) {
            "csubj" => {
                format!("Oração subordinada substantiva subjetiva{reduced}: é o sujeito de {on}.")
            }
            "ccomp" | "xcomp" => {
                let head = self.parsed[i].head?;
                if self.main_verb(head) == Some(i) {
                    return None;
                }
                if self.parsed[i].deprel == "ccomp:speech" {
                    return Some(format!("Oração com a fala citada por {on}."));
                }
                let prep = self
                    .children(i)
                    .filter(|c| matches!(self.base(*c), "mark" | "case"))
                    .any(|c| self.parsed[c].upos == "ADP");
                let kind = match self.parsed[head].upos.as_str() {
                    "VERB" if prep && self.lang == Lang::Pt => "objetiva indireta",
                    "VERB" => "objetiva direta",
                    "AUX" => "predicativa",
                    _ => "completiva nominal",
                };
                format!("Oração subordinada substantiva {kind}{reduced}: completa {on}.")
            }
            "advcl" => {
                let kind = mark_word
                    .as_deref()
                    .and_then(lex::adverbial_clause)
                    .map(|k| format!(" {k}"))
                    .unwrap_or_default();
                format!(
                    "Oração subordinada adverbial{kind}{reduced}: dá uma circunstância de {on}."
                )
            }
            "acl" if self.parsed[i].deprel == "acl:relcl" => {
                let head = self.parsed[i].head?;
                let first = (0..=i)
                    .find(|c| *c > head && self.within(*c, i))
                    .unwrap_or(i);
                let comma = first > 0 && matches!(self.forms[first - 1], "," | "—" | "–" | "(");
                let kind = if comma || self.forms[first] == "," {
                    "explicativa"
                } else {
                    "restritiva"
                };
                format!("Oração subordinada adjetiva {kind}: caracteriza {on}.")
            }
            "acl" => {
                let noun = self.lemma(self.parsed[i].head?);
                let prep = mark_word.unwrap_or_default();
                if self.lang == Lang::Pt && lex::noun_takes(&noun, &prep) {
                    format!(
                        "Oração subordinada substantiva completiva nominal{reduced}: completa {on}."
                    )
                } else {
                    format!("Oração subordinada adjetiva{reduced}: caracteriza {on}.")
                }
            }
            "conj" => {
                let kind = self
                    .child(i, &["cc"])
                    .and_then(|c| lex::coordination(self.forms[c]))
                    .map(|k| format!("sindética {k}"))
                    .unwrap_or_else(|| "assindética".into());
                format!("Oração coordenada {kind}: vem somada à de {on}.")
            }
            "parataxis" => "Oração intercalada ou solta, sem conjunção.".into(),
            _ => return None,
        })
    }

    fn within(&self, mut i: usize, top: usize) -> bool {
        for _ in 0..=self.parsed.len() {
            if i == top {
                return true;
            }
            match self.parsed[i].head {
                Some(h) => i = h,
                None => return false,
            }
        }
        false
    }

    /// As palavras do termo, sem as orações penduradas nele.
    fn term_text(&self, core: usize) -> String {
        let words: Vec<usize> = (0..self.parsed.len())
            .filter(|w| self.within(*w, core))
            .filter(|w| {
                let mut at = *w;
                while at != core {
                    if matches!(
                        self.base(at),
                        "acl" | "appos" | "parataxis" | "advcl" | "punct"
                    ) {
                        return false;
                    }
                    at = self.parsed[at].head.unwrap_or(core);
                }
                true
            })
            .collect();
        format!("“{}”", self.join(&words))
    }

    /// Junta as palavras; quando as duas partes de "da" entram, volta a
    /// ser "da".
    fn join(&self, words: &[usize]) -> String {
        let mut out: Vec<&str> = Vec::new();
        let mut at = 0;
        while at < words.len() {
            let w = words[at];
            let whole = words.get(at + 1).is_some_and(|n| {
                self.spans[w].as_ptr() == self.spans[*n].as_ptr()
                    && self.spans[w].len() == self.spans[*n].len()
            });
            out.push(if whole { self.spans[w] } else { self.forms[w] });
            at += if whole { 2 } else { 1 };
        }
        out.join(" ")
    }

    /// O verbo da oração como aparece: "tinha feito", ou "é" em "é bom".
    fn verb_quote(&self, i: usize) -> String {
        if let Some(cop) = self.child(i, &["cop"]) {
            return self.quote(cop);
        }
        let mut words: Vec<usize> = self
            .children(i)
            .filter(|c| self.base(*c) == "aux")
            .chain([i])
            .collect();
        words.sort_unstable();
        format!("“{}”", self.join(&words))
    }
}

/// Classe, nome completo e os detalhes (gênero, número, tempo...).
fn classify(p: &Parsed, form: &str, lang: Lang) -> (Class, String, Vec<(String, String)>) {
    use Class as C;
    let kind = feat(p, "PronType");
    let lemma = p.lemma.to_lowercase();
    let pronoun = |adjective: bool| -> String {
        let suffix = if adjective { " (adjetivo)" } else { "" };
        let possessive = feat(p, "Poss") == "Yes";
        match kind {
            _ if possessive => format!("Pronome possessivo{suffix}"),
            "Prs" => match (feat(p, "Case"), lang) {
                _ if ["você", "vocês", "senhor", "senhora"].contains(&lemma.as_str()) => {
                    "Pronome de tratamento".into()
                }
                _ if feat(p, "Reflex") == "Yes" => "Pronome reflexivo".into(),
                ("Nom", Lang::En) => "Pronome pessoal sujeito".into(),
                ("Acc" | "Dat", Lang::En) => "Pronome pessoal objeto".into(),
                _ if form.eq_ignore_ascii_case("se") => "Pronome pessoal oblíquo átono".into(),
                ("Nom", _) => "Pronome pessoal do caso reto".into(),
                _ if ["mim", "ti", "si", "comigo", "contigo", "consigo"]
                    .contains(&form.to_lowercase().as_str()) =>
                {
                    "Pronome pessoal oblíquo tônico".into()
                }
                ("Acc" | "Dat", _) => "Pronome pessoal oblíquo átono".into(),
                _ => "Pronome pessoal".into(),
            },
            "Dem" => format!("Pronome demonstrativo{suffix}"),
            "Rel" => "Pronome relativo".into(),
            "Int" => format!("Pronome interrogativo{suffix}"),
            _ => format!("Pronome indefinido{suffix}"),
        }
    };
    let (class, name) = match p.upos.as_str() {
        "NOUN" => (C::Noun, "Substantivo comum".to_string()),
        "PROPN" => (C::Noun, "Substantivo próprio".into()),
        "DET" if kind == "Art" => (
            C::Article,
            if feat(p, "Definite") == "Ind" {
                "Artigo indefinido"
            } else {
                "Artigo definido"
            }
            .into(),
        ),
        "DET" => (C::Pronoun, pronoun(true)),
        "ADJ" if feat(p, "NumType") == "Ord" => (C::Numeral, "Numeral ordinal".into()),
        "ADJ" if lex::is_indefinite(&lemma) => (C::Pronoun, "Pronome indefinido (adjetivo)".into()),
        "ADJ" => (
            C::Adjective,
            match feat(p, "Degree") {
                "Cmp" => "Adjetivo no comparativo",
                "Sup" => "Adjetivo no superlativo",
                _ => "Adjetivo",
            }
            .into(),
        ),
        "NUM" => (
            C::Numeral,
            match feat(p, "NumType") {
                "Ord" => "Numeral ordinal",
                "Frac" => "Numeral fracionário",
                _ => "Numeral cardinal",
            }
            .into(),
        ),
        "PRON" => (C::Pronoun, pronoun(false)),
        "VERB" => (C::Verb, "Verbo".into()),
        "AUX" => (
            C::Verb,
            if p.deprel == "cop" {
                "Verbo de ligação"
            } else {
                "Verbo auxiliar"
            }
            .into(),
        ),
        "ADV" => {
            let kind = lex::circumstance(form, None);
            (
                C::Adverb,
                match kind {
                    Some(k) => format!("Advérbio de {k}"),
                    None => "Advérbio".into(),
                },
            )
        }
        "ADP" => (C::Preposition, "Preposição".into()),
        "CCONJ" => (
            C::Conjunction,
            match lex::coordination(form) {
                Some(k) => format!("Conjunção coordenativa {k}"),
                None => "Conjunção coordenativa".into(),
            },
        ),
        "SCONJ" => (
            C::Conjunction,
            match lex::adverbial_clause(form) {
                Some(k) => format!("Conjunção subordinativa {k}"),
                None => "Conjunção subordinativa".into(),
            },
        ),
        "INTJ" => (C::Interjection, "Interjeição".into()),
        "PART" if feat(p, "Polarity") == "Neg" => (C::Adverb, "Advérbio de negação".into()),
        "PART" if lemma == "to" => (C::Particle, "Partícula do infinitivo".into()),
        "PART" => (C::Particle, "Marca de posse".into()),
        "PUNCT" => (C::Punctuation, "Sinal de pontuação".into()),
        "SYM" => (C::Other, "Símbolo".into()),
        _ => (C::Other, "Palavra estrangeira ou sem classe".into()),
    };
    (class, name, details(p, class, lang))
}

/// Tempo e modo com os nomes da escola.
fn tense(p: &Parsed, lang: Lang) -> (Option<&'static str>, Option<&'static str>) {
    let tense = feat(p, "Tense");
    if lang == Lang::En {
        let mood = match feat(p, "Mood") {
            "Imp" => Some("imperativo"),
            "Sub" => Some("subjuntivo"),
            "Ind" => Some("indicativo"),
            _ => None,
        };
        let time = match tense {
            "Past" => Some("passado simples (simple past)"),
            "Pres" => Some("presente simples (simple present)"),
            _ => None,
        };
        return (mood, time);
    }
    match feat(p, "Mood") {
        "Ind" => (
            Some("indicativo"),
            match tense {
                "Pres" => Some("presente"),
                "Past" => Some("pretérito perfeito"),
                "Imp" => Some("pretérito imperfeito"),
                "Pqp" => Some("pretérito mais-que-perfeito"),
                "Fut" => Some("futuro do presente"),
                _ => None,
            },
        ),
        "Cnd" => (Some("indicativo"), Some("futuro do pretérito")),
        "Sub" => (
            Some("subjuntivo"),
            match tense {
                "Pres" => Some("presente"),
                "Past" | "Imp" => Some("pretérito imperfeito"),
                "Fut" => Some("futuro"),
                _ => None,
            },
        ),
        "Imp" => (Some("imperativo"), None),
        _ => (None, None),
    }
}

fn details(p: &Parsed, class: Class, lang: Lang) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut put = |k: &str, v: Option<&str>| {
        if let Some(v) = v {
            out.push((k.to_string(), v.to_string()));
        }
    };
    if matches!(
        class,
        Class::Punctuation | Class::Preposition | Class::Conjunction
    ) {
        return out;
    }
    let finite = feat(p, "VerbForm") == "Fin" || !feat(p, "Mood").is_empty();
    if class == Class::Verb {
        let (mood, time) = tense(p, lang);
        if finite {
            put("Tempo", time);
            put("Modo", mood);
        } else {
            put(
                "Forma nominal",
                match (feat(p, "VerbForm"), feat(p, "Tense"), lang) {
                    ("Inf", ..) => Some("infinitivo"),
                    ("Ger", _, Lang::En) => Some("gerúndio (-ing)"),
                    ("Ger", ..) => Some("gerúndio"),
                    ("Part", "Pres", Lang::En) => Some("particípio presente (-ing)"),
                    ("Part", _, Lang::En) => Some("particípio passado (past participle)"),
                    ("Part", ..) => Some("particípio"),
                    _ => None,
                },
            );
        }
        put("Voz", (feat(p, "Voice") == "Pass").then_some("passiva"));
    }
    put(
        "Pessoa",
        match feat(p, "Person") {
            "1" => Some("1ª"),
            "2" => Some("2ª"),
            "3" => Some("3ª"),
            _ => None,
        },
    );
    put(
        "Número",
        match feat(p, "Number") {
            "Sing" => Some("singular"),
            "Plur" => Some("plural"),
            _ => None,
        },
    );
    put(
        "Gênero",
        match feat(p, "Gender") {
            "Masc" => Some("masculino"),
            "Fem" => Some("feminino"),
            "Neut" => Some("neutro"),
            _ => None,
        },
    );
    out
}

/// Funções que formam um termo por si (as outras ficam dentro de um).
fn opens_term(f: Function) -> bool {
    use Function as F;
    !matches!(
        f,
        F::AdnominalAdjunct | F::NominalComplement | F::Expression | F::Punctuation
    )
}

/// Explica a frase inteira.
pub fn explain(sentence: &str, analysis: &Analysis, lang: Lang) -> Sentence {
    let parsed = &analysis.parsed;
    let tree = Tree {
        parsed,
        forms: analysis.words.iter().map(|w| w.form.as_str()).collect(),
        spans: analysis
            .words
            .iter()
            .map(|w| &sentence[w.start..w.end])
            .collect(),
        lang,
    };
    let utf16 = |bytes: usize| sentence[..bytes].encode_utf16().count();
    let mut words: Vec<Word> = parsed
        .iter()
        .zip(&analysis.words)
        .enumerate()
        .map(|(i, (p, w))| {
            let (class, class_name, details) = classify(p, &w.form, lang);
            let r = tree.role(i, 0);
            let offset = utf16(w.start);
            let sure = p.deprel_confidence >= SURE || r.function == Function::Punctuation;
            Word {
                form: w.form.clone(),
                lemma: p.lemma.clone(),
                offset,
                length: utf16(w.end) - offset,
                class,
                class_name,
                function: r.function,
                function_name: r.name,
                details,
                notes: r
                    .note
                    .into_iter()
                    .map(|n| n.trim().to_string())
                    .filter(|n| !n.is_empty())
                    .collect(),
                class_doubt: p.upos_confidence < SURE,
                function_doubt: r.doubt.or_else(|| {
                    (!sure).then(|| "O analisador não tem certeza desta função.".to_string())
                }),
                class_corrected: false,
                function_corrected: false,
                head: p.head,
                term: None,
            }
        })
        .collect();
    let terms = group(&mut words, &tree);
    Sentence { words, terms }
}

/// Junta as palavras nos termos.
fn group(words: &mut [Word], tree: &Tree) -> Vec<Term> {
    use Function as F;
    // Quem segura cada palavra: a mais próxima, para cima, que abre um termo.
    let anchor: Vec<Option<usize>> = (0..words.len())
        .map(|i| {
            if words[i].function == F::Punctuation {
                return None;
            }
            let mut at = i;
            for _ in 0..words.len() {
                let f = words[at].function;
                let head = tree.parsed[at].head;
                // A preposição faz parte do termo que ela abre, o advérbio
                // de um adjetivo fica com ele e o auxiliar, com o verbo.
                let inside = match f {
                    F::Connective => tree.base(at) == "case",
                    F::AdverbialAdjunct => head.is_some_and(|h| {
                        !matches!(tree.parsed[h].upos.as_str(), "VERB" | "AUX")
                            && tree.child(h, &["cop"]).is_none()
                    }),
                    F::AuxiliaryVerb => tree.base(at) == "aux",
                    // "livros e cadernos" é um objeto só.
                    F::Verb | F::LinkingVerb | F::Other | F::VerbPronoun => false,
                    _ => tree.base(at) == "conj",
                };
                if opens_term(f) && !inside {
                    return Some(at);
                }
                match head {
                    Some(h) => at = h,
                    None => return Some(at),
                }
            }
            None
        })
        .collect();
    let mut terms: Vec<Term> = Vec::new();
    for i in 0..words.len() {
        let Some(core) = anchor[i] else { continue };
        // O primeiro verbo da locução fica junto do principal.
        let core = if words[core].function == F::AuxiliaryVerb {
            tree.main_verb(core).unwrap_or(core)
        } else {
            core
        };
        let index = terms
            .iter()
            .position(|t| t.core == core)
            .unwrap_or_else(|| {
                terms.push(Term {
                    function: words[core].function,
                    name: words[core].function_name.clone(),
                    words: Vec::new(),
                    core,
                });
                terms.len() - 1
            });
        terms[index].words.push(i);
        words[i].term = Some(index);
    }
    terms
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words;

    /// Frase com a análise escrita à mão: classe, traços, lema, dependência
    /// (a partir de 1; 0 é a raiz) e relação.
    fn explained(sentence: &str, lang: Lang, rows: &[(&str, &str, &str, usize, &str)]) -> Sentence {
        let words: Vec<words::Word> = words::split(sentence, lang)
            .into_iter()
            .flat_map(|variants| variants.into_iter().next().unwrap_or_default())
            .collect();
        assert_eq!(words.len(), rows.len(), "{words:?}");
        let parsed = rows
            .iter()
            .map(|(upos, feats, lemma, head, deprel)| Parsed {
                upos: upos.to_string(),
                feats: feats
                    .split('|')
                    .filter_map(|f| f.split_once('='))
                    .map(|(k, v)| (k.into(), v.into()))
                    .collect(),
                lemma: lemma.to_string(),
                head: head.checked_sub(1),
                deprel: deprel.to_string(),
                upos_confidence: 1.0,
                deprel_confidence: 1.0,
            })
            .collect();
        explain(sentence, &Analysis { words, parsed }, lang)
    }

    fn term_names(s: &Sentence) -> Vec<(String, &str)> {
        s.terms
            .iter()
            .map(|t| {
                let forms: Vec<&str> = t.words.iter().map(|w| s.words[*w].form.as_str()).collect();
                (forms.join(" "), t.name.as_str())
            })
            .collect()
    }

    const FIN: &str = "Mood=Ind|Tense=Pres|Person=3|Number=Sing|VerbForm=Fin";

    #[test]
    fn terms_group_the_words_and_name_the_objects() {
        let s = explained(
            "O menino gosta da escola.",
            Lang::Pt,
            &[
                ("DET", "PronType=Art|Definite=Def", "o", 2, "det"),
                ("NOUN", "Gender=Masc|Number=Sing", "menino", 3, "nsubj"),
                ("VERB", FIN, "gostar", 0, "root"),
                ("ADP", "", "de", 6, "case"),
                ("DET", "PronType=Art|Definite=Def", "o", 6, "det"),
                ("NOUN", "Gender=Fem|Number=Sing", "escola", 3, "obl"),
                ("PUNCT", "", ".", 3, "punct"),
            ],
        );
        assert_eq!(
            term_names(&s),
            [
                ("O menino".to_string(), "Sujeito"),
                ("gosta".to_string(), "Verbo transitivo indireto"),
                ("de a escola".to_string(), "Objeto indireto"),
            ]
        );
        assert_eq!(s.words[0].class_name, "Artigo definido");
        assert_eq!((s.words[3].offset, s.words[3].length), (15, 2));
        assert_eq!((s.words[4].offset, s.words[4].length), (15, 2));
        assert_eq!(s.words[6].term, None);
    }

    #[test]
    fn a_correction_changes_the_word_and_its_term() {
        let mut s = explained(
            "Choveu ontem.",
            Lang::Pt,
            &[
                ("VERB", FIN, "chover", 0, "root"),
                ("ADV", "", "ontem", 1, "advmod"),
                ("PUNCT", "", ".", 1, "punct"),
            ],
        );
        s.correct(1, Some(Class::Noun), Some(Function::Subject));
        assert_eq!(s.words[1].class_name, "Substantivo");
        assert!(s.words[1].class_corrected && s.words[1].function_corrected);
        let term = &s.terms[s.words[1].term.unwrap()];
        assert_eq!(term.function, Function::Subject);
        // Palavra que não existe: nada acontece.
        s.correct(99, Some(Class::Verb), None);
    }

    #[test]
    fn se_makes_the_object_a_subject() {
        let s = explained(
            "Vendem-se casas.",
            Lang::Pt,
            &[
                ("VERB", FIN, "vender", 0, "root"),
                ("PRON", "PronType=Prs|Person=3", "se", 1, "expl:impers"),
                ("NOUN", "Number=Plur", "casa", 1, "obj"),
                ("PUNCT", "", ".", 1, "punct"),
            ],
        );
        assert_eq!(s.words[1].function_name, "Partícula apassivadora");
        assert_eq!(s.words[2].function, Function::Subject);
    }

    #[test]
    fn a_term_that_only_the_meaning_decides_is_flagged() {
        let s = explained(
            "Ele viajou com a mala.",
            Lang::Pt,
            &[
                ("PRON", "PronType=Prs|Case=Nom", "ele", 2, "nsubj"),
                ("VERB", FIN, "viajar", 0, "root"),
                ("ADP", "", "com", 5, "case"),
                ("DET", "PronType=Art", "o", 5, "det"),
                ("NOUN", "", "mala", 2, "obl"),
                ("PUNCT", "", ".", 2, "punct"),
            ],
        );
        assert_eq!(s.words[4].function, Function::AdverbialAdjunct);
        assert!(s.words[4].function_doubt.is_some());
        assert!(s.words[0].function_doubt.is_none());
    }

    #[test]
    fn weather_has_no_subject_and_hidden_subjects_are_named() {
        let end = ("PUNCT", "", ".", 1, "punct");
        let rain = explained(
            "Choveu.",
            Lang::Pt,
            &[("VERB", FIN, "chover", 0, "root"), end],
        );
        assert_eq!(
            rain.words[0].notes,
            ["Oração sem sujeito: o verbo é impessoal."]
        );
        let we = "Mood=Ind|Tense=Past|Person=1|Number=Plur|VerbForm=Fin";
        let left = explained("Saímos.", Lang::Pt, &[("VERB", we, "sair", 0, "root"), end]);
        assert_eq!(left.words[0].notes, ["Sujeito oculto: nós."]);
        assert!(
            left.words[0]
                .details
                .contains(&("Tempo".into(), "pretérito perfeito".into()))
        );
    }

    #[test]
    fn low_confidence_becomes_doubt() {
        let mut p = Parsed {
            upos: "INTJ".into(),
            feats: vec![],
            lemma: "oi".into(),
            head: None,
            deprel: "root".into(),
            upos_confidence: 0.5,
            deprel_confidence: 0.5,
        };
        let words = || {
            words::split("Oi", Lang::Pt)
                .into_iter()
                .flat_map(|v| v.into_iter().next().unwrap_or_default())
                .collect::<Vec<_>>()
        };
        let run = |p: &Parsed| {
            let analysis = Analysis {
                words: words(),
                parsed: vec![p.clone()],
            };
            explain("Oi", &analysis, Lang::Pt).words.remove(0)
        };
        let doubtful = run(&p);
        assert!(doubtful.class_doubt && doubtful.function_doubt.is_some());
        p.upos_confidence = 1.0;
        assert!(!run(&p).class_doubt);
    }
}
