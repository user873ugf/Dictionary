//! Confere tempo, modo e pessoa dos verbos em português com as formas do
//! dicionário. O modelo às vezes escolhe uma leitura que a forma não tem
//! ("Dei" na 3ª pessoa); o dicionário sabe as que ela pode ter.

use crate::net::Parsed;

/// Uma leitura possível de uma forma, com as tags do dicionário
/// ("first-person", "singular", "indicative", "past"...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub lemma: String,
    pub tags: Vec<String>,
}

/// Modo, tempo, pessoa e número, como o modelo os escreve.
type Inflection = [Option<&'static str>; 4];
const NAMES: [&str; 4] = ["Mood", "Tense", "Person", "Number"];
/// Quanto cada traço pesa ao escolher entre as leituras possíveis.
const WEIGHTS: [u32; 4] = [4, 4, 2, 2];

fn inflection(tags: &[String]) -> Option<Inflection> {
    let has = |t: &str| tags.iter().any(|x| x == t);
    if [
        "infinitive",
        "participle",
        "gerund",
        "archaic",
        "obsolete",
        "nonstandard",
    ]
    .iter()
    .any(|t| has(t))
    {
        return None;
    }
    let (mood, tense) = if has("subjunctive") {
        let tense = if has("future") {
            "Fut"
        } else if has("past") || has("imperfect") {
            "Imp"
        } else {
            "Pres"
        };
        ("Sub", Some(tense))
    } else if has("imperative") {
        ("Imp", None)
    } else if has("conditional") || (has("future") && has("past")) {
        ("Cnd", None)
    } else if has("indicative") || has("preterite") || has("imperfect") || has("pluperfect") {
        let tense = if has("pluperfect") {
            "Pqp"
        } else if has("future") {
            "Fut"
        } else if has("continuative") || has("imperfect") {
            "Imp"
        } else if has("past") || has("preterite") {
            "Past"
        } else {
            "Pres"
        };
        ("Ind", Some(tense))
    } else {
        return None;
    };
    let person = ["first-person", "second-person", "third-person"]
        .iter()
        .position(|p| has(p))
        .map(|i| ["1", "2", "3"][i])?;
    let number = if has("plural") {
        "Plur"
    } else if has("singular") {
        "Sing"
    } else {
        return None;
    };
    Some([Some(mood), tense, Some(person), Some(number)])
}

fn current(p: &Parsed) -> [Option<&str>; 4] {
    let get = |name: &str| {
        p.feats
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    };
    let mood = get("Mood");
    // O modelo escreve o imperfeito do subjuntivo ora "Imp", ora "Past".
    let tense = match (mood, get("Tense")) {
        (Some("Sub"), Some("Past")) => Some("Imp"),
        (Some("Imp" | "Cnd"), _) => None,
        (_, t) => t,
    };
    [mood, tense, get("Person"), get("Number")]
}

/// Troca a leitura do modelo se a forma não puder tê-la. Devolve se mudou.
pub fn correct(p: &mut Parsed, readings: &[Reading]) -> bool {
    let finite = p.feats.iter().any(|(k, _)| k == "Mood");
    if !finite || !matches!(p.upos.as_str(), "VERB" | "AUX") {
        return false;
    }
    // Só o lema do modelo; se nenhuma leitura for dele, o lema é que está
    // errado, e só dá para trocar quando o dicionário tem um só.
    let same: Vec<&Reading> = readings.iter().filter(|r| r.lemma == p.lemma).collect();
    let wrong_lemma = same.is_empty();
    let pool: Vec<&Reading> = if wrong_lemma {
        let first = readings.first().map(|r| r.lemma.as_str());
        if readings.iter().any(|r| Some(r.lemma.as_str()) != first) {
            return false;
        }
        readings.iter().collect()
    } else {
        same
    };
    let options: Vec<(Inflection, &Reading)> = pool
        .into_iter()
        .filter_map(|r| inflection(&r.tags).map(|i| (i, r)))
        .collect();
    let now = current(p);
    let score = |i: &Inflection| -> u32 {
        (0..4)
            .filter(|k| i[*k] == now[*k])
            .map(|k| WEIGHTS[k])
            .sum()
    };
    let Some((best, reading)) = options
        .iter()
        .enumerate()
        .max_by_key(|(n, (i, _))| (score(i), std::cmp::Reverse(*n)))
        .map(|(_, o)| o)
    else {
        return false;
    };
    if *best == now && !wrong_lemma {
        return false;
    }
    let lemma = reading.lemma.clone();
    p.feats.retain(|(k, _)| !NAMES.contains(&k.as_str()));
    for (name, value) in NAMES.iter().zip(best) {
        if let Some(value) = value {
            p.feats.push((name.to_string(), value.to_string()));
        }
    }
    p.lemma = lemma;
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verb(lemma: &str, mood: &str, tense: &str, person: &str) -> Parsed {
        Parsed {
            upos: "VERB".into(),
            feats: [
                ("Mood", mood),
                ("Tense", tense),
                ("Person", person),
                ("Number", "Sing"),
                ("VerbForm", "Fin"),
            ]
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
            lemma: lemma.into(),
            head: None,
            deprel: "root".into(),
            upos_confidence: 1.0,
            deprel_confidence: 1.0,
        }
    }

    fn reading(lemma: &str, tags: &str) -> Reading {
        Reading {
            lemma: lemma.into(),
            tags: tags.split(' ').map(String::from).collect(),
        }
    }

    #[test]
    fn a_reading_the_form_cannot_have_is_replaced() {
        let mut dei = verb("dar", "Ind", "Past", "3");
        let only = [reading("dar", "first-person singular indicative past")];
        assert!(correct(&mut dei, &only));
        assert_eq!(current(&dei)[2], Some("1"));
        assert!(!correct(&mut dei, &only));
        assert!(dei.feats.contains(&("VerbForm".into(), "Fin".into())));
    }

    #[test]
    fn a_possible_reading_stays() {
        // "fala": 3ª do presente ou 2ª do imperativo.
        let mut fala = verb("falar", "Ind", "Pres", "3");
        let both = [
            reading("falar", "second-person singular imperative affirmative"),
            reading("falar", "third-person singular indicative present"),
        ];
        assert!(!correct(&mut fala, &both));
        let mut falasse = verb("falar", "Sub", "Past", "3");
        let past = [reading("falar", "third-person singular subjunctive past")];
        assert!(!correct(&mut falasse, &past));
    }

    #[test]
    fn an_unknown_lemma_is_fixed_only_when_there_is_one_choice() {
        let mut chova = verb("chovar", "Ind", "Pres", "3");
        let rain = reading("chover", "third-person singular subjunctive present");
        assert!(correct(&mut chova, std::slice::from_ref(&rain)));
        assert_eq!(chova.lemma, "chover");
        assert_eq!(current(&chova)[0], Some("Sub"));

        let mut foi = verb("xer", "Ind", "Past", "3");
        let past = "third-person singular indicative past";
        assert!(!correct(
            &mut foi,
            &[reading("ser", past), reading("ir", past)]
        ));
        assert!(!correct(&mut foi, &[]));
    }
}
