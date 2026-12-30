//! Divide a frase nas palavras que o modelo espera: separa a pontuação,
//! desfaz as contrações do português ("da" = de + a), solta os pronomes do
//! verbo ("fazê-lo" = fazer + lo) e as formas curtas do inglês ("don't").

use lang_detect::Lang;

/// Uma palavra para analisar e o trecho da frase (em bytes) de onde veio.
/// As duas partes de uma contração apontam para o mesmo trecho.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub form: String,
    pub start: usize,
    pub end: usize,
}

/// Uma divisão possível de um trecho.
pub type Split = Vec<Word>;

/// Os trechos da frase em ordem. Quase sempre há uma divisão só; "nos" e
/// "consigo" têm duas, e o modelo decide pela frase.
pub fn split(sentence: &str, lang: Lang) -> Vec<Vec<Split>> {
    let mut out = Vec::new();
    let mut start = None;
    let ends = sentence
        .char_indices()
        .filter(|(_, c)| c.is_whitespace())
        .map(|(i, c)| (i, i + c.len_utf8()))
        .chain([(sentence.len(), sentence.len())]);
    let mut from = 0;
    for (end, next) in ends {
        if end > from {
            start = Some(from);
        }
        if let Some(s) = start.take() {
            let last = sentence[next..].trim().is_empty();
            chunk(sentence, s, end, last, lang, &mut out);
        }
        from = next;
    }
    out
}

const OPENING: &str = "([{\"'“‘«„¿¡—–-…*_/";
const CLOSING: &str = ".,;:!?)]}\"'”’»…%*_—–-/";
const CURRENCY: [&str; 6] = ["R$", "US$", "U$", "$", "€", "£"];

/// Abreviações que levam o ponto junto no meio da frase.
const ABBREVIATIONS: &[&str] = &[
    "sr", "sra", "srs", "sras", "srta", "dr", "dra", "drs", "prof", "profa", "exmo", "exma", "av",
    "al", "tel", "etc", "pág", "págs", "p", "pp", "art", "arts", "vol", "ed", "cap", "obs", "ex",
    "min", "máx", "séc", "gov", "dep", "gen", "cel", "cap", "sto", "sta", "cia", "ltda", "jr",
    "mr", "mrs", "ms", "st", "vs", "inc", "ltd", "co", "corp", "no", "fig", "jan", "fev", "feb",
    "mar", "abr", "apr", "jun", "jul", "ago", "aug", "set", "sep", "sept", "out", "oct", "nov",
    "dez", "dec",
];

fn single(sentence: &str, start: usize, end: usize) -> Vec<Split> {
    vec![vec![word(&sentence[start..end], start, end)]]
}

fn word(form: &str, start: usize, end: usize) -> Word {
    Word {
        form: form.to_string(),
        start,
        end,
    }
}

fn is_address(s: &str) -> bool {
    let lower = s.to_lowercase();
    lower.contains("://")
        || lower.starts_with("www.")
        || (s.contains('@') && s.len() > 1)
        || (s.starts_with('#') && s.len() > 1)
        || [".com", ".br", ".org", ".net", ".gov"].iter().any(|d| {
            lower
                .find(d)
                .is_some_and(|i| i > 0 && !lower[i + d.len()..].starts_with(char::is_alphanumeric))
        })
}

/// Fica com o ponto: "Sr.", "J.", "a.C.".
fn keeps_dot(core: &str, last: bool) -> bool {
    let body = &core[..core.len() - 1];
    let inner_dot =
        body.contains('.') && !body.ends_with('.') && body.chars().any(char::is_alphabetic);
    let initial = body.chars().count() == 1 && body.chars().all(char::is_uppercase);
    // "no" e "set" só são abreviações com maiúscula ("No. 5").
    let word_too = [
        "no", "set", "out", "mar", "ex", "al", "co", "gen", "dec", "min",
    ];
    let lower = body.to_lowercase();
    let listed = ABBREVIATIONS.contains(&lower.as_str())
        && (!word_too.contains(&lower.as_str()) || body.starts_with(char::is_uppercase));
    inner_dot || (!last && (initial || listed))
}

/// Um trecho sem espaços.
fn chunk(
    sentence: &str,
    start: usize,
    end: usize,
    last: bool,
    lang: Lang,
    out: &mut Vec<Vec<Split>>,
) {
    let (mut a, mut b) = (start, end);
    // Sinais do começo.
    while a < b {
        let c = sentence[a..b].chars().next().unwrap();
        let rest = &sentence[a + c.len_utf8()..b];
        // "-5", "'s" e "'em" não são sinais soltos.
        let glued = (c == '-' && rest.starts_with(|c: char| c.is_ascii_digit()))
            || (c == '/' && rest.contains('/'));
        if !OPENING.contains(c) || glued {
            break;
        }
        let run = run_end(sentence, a, b, c);
        out.push(single(sentence, a, run));
        a = run;
    }
    if let Some(sign) = CURRENCY
        .iter()
        .find(|s| sentence[a..b].starts_with(**s) && sentence[a..b].len() > s.len())
    {
        out.push(single(sentence, a, a + sign.len()));
        a += sign.len();
    }
    // Sinais do fim, de trás para a frente.
    let mut tail = Vec::new();
    while a < b {
        let core = &sentence[a..b];
        let c = core.chars().next_back().unwrap();
        if !CLOSING.contains(c) || (c == '.' && keeps_dot(core, last && tail.is_empty())) {
            break;
        }
        // "aluno(a)" fica inteiro.
        if c == ')' && core.find('(').is_some_and(|i| i > 0) {
            break;
        }
        if lang == Lang::En
            && core.len() > 1
            && (c == '\'' || c == '’')
            && core.ends_with(['s', 'S'])
        {
            break;
        }
        let run = core
            .char_indices()
            .rev()
            .take_while(|(_, x)| *x == c || (is_stop(c) && is_stop(*x)))
            .last()
            .map_or(a, |(i, _)| a + i);
        tail.push(single(sentence, run, b));
        b = run;
    }
    if a < b {
        core(sentence, a, b, lang, out);
    }
    out.extend(tail.into_iter().rev());
}

fn is_stop(c: char) -> bool {
    matches!(c, '.' | '!' | '?')
}

/// Fim da sequência do mesmo sinal ("--", "...").
fn run_end(sentence: &str, a: usize, b: usize, c: char) -> usize {
    sentence[a..b]
        .char_indices()
        .find(|(_, x)| *x != c)
        .map_or(b, |(i, _)| a + i)
}

/// O miolo do trecho, já sem os sinais das pontas.
fn core(sentence: &str, a: usize, b: usize, lang: Lang, out: &mut Vec<Vec<Split>>) {
    let s = &sentence[a..b];
    if is_address(s) {
        out.push(single(sentence, a, b));
        return;
    }
    // Sinal sem espaço entre duas palavras: "casa,carro", "sim—não".
    let mut previous = None;
    for (i, c) in s.char_indices() {
        let next = s[i + c.len_utf8()..].chars().next();
        let letters =
            previous.is_some_and(char::is_alphabetic) && next.is_some_and(char::is_alphabetic);
        let breaks = match c {
            ',' | ';' | ':' | '!' | '?' => letters,
            '—' | '–' | '…' | '"' | '“' | '”' | '(' => {
                previous.is_some() && next.is_some()
            }
            _ => false,
        };
        let optional = c == '(' && s.ends_with(')');
        if breaks && !optional {
            core(sentence, a, a + i, lang, out);
            out.push(single(sentence, a + i, a + i + c.len_utf8()));
            core(sentence, a + i + c.len_utf8(), b, lang, out);
            return;
        }
        previous = Some(c);
    }
    match lang {
        Lang::Pt => out.push(portuguese(s, a)),
        Lang::En => english(sentence, a, b, out),
        _ => out.push(single(sentence, a, b)),
    }
}

/// As duas partes de uma contração do português.
fn contraction(lower: &str) -> Option<(&'static str, String)> {
    let fixed = [
        ("ao", "a", "o"),
        ("aos", "a", "os"),
        ("à", "a", "a"),
        ("às", "a", "as"),
        ("àquele", "a", "aquele"),
        ("àqueles", "a", "aqueles"),
        ("àquela", "a", "aquela"),
        ("àquelas", "a", "aquelas"),
        ("àquilo", "a", "aquilo"),
        ("pelo", "por", "o"),
        ("pela", "por", "a"),
        ("pelos", "por", "os"),
        ("pelas", "por", "as"),
        ("pro", "para", "o"),
        ("pros", "para", "os"),
        ("comigo", "com", "mim"),
        ("contigo", "com", "ti"),
        ("consigo", "com", "si"),
        ("conosco", "com", "nós"),
        ("connosco", "com", "nós"),
        ("convosco", "com", "vós"),
        ("dentre", "de", "entre"),
        ("daqui", "de", "aqui"),
        ("daí", "de", "aí"),
        ("dali", "de", "ali"),
    ];
    if let Some((_, p, r)) = fixed.iter().find(|(w, ..)| *w == lower) {
        return Some((p, r.to_string()));
    }
    let (prep, rest) = match lower.chars().next()? {
        'd' => ("de", &lower[1..]),
        'n' => ("em", &lower[1..]),
        _ => return None,
    };
    const AFTER: &[&str] = &[
        "o", "a", "os", "as", "ele", "ela", "eles", "elas", "este", "esta", "estes", "estas",
        "esse", "essa", "esses", "essas", "aquele", "aquela", "aqueles", "aquelas", "isto", "isso",
        "aquilo", "um", "uma", "uns", "umas", "outro", "outra", "outros", "outras",
    ];
    // "duns" e "numas" sim; "nuns" também; "dum" é raro mas existe.
    AFTER.contains(&rest).then(|| (prep, rest.to_string()))
}

/// Copia a caixa de `model` ("No" → "Em", "DA" → "DE").
fn with_case(text: &str, model: &str) -> String {
    let upper = model.chars().filter(|c| c.is_uppercase()).count();
    if upper > 1 && upper == model.chars().count() {
        text.to_uppercase()
    } else if model.starts_with(char::is_uppercase) {
        let mut chars = text.chars();
        chars
            .next()
            .map(|c| c.to_uppercase().chain(chars).collect())
            .unwrap_or_default()
    } else {
        text.to_string()
    }
}

const CLITICS: &[&str] = &[
    "me", "te", "se", "lhe", "lhes", "nos", "vos", "o", "a", "os", "as", "lo", "la", "los", "las",
    "no", "na", "nas",
];

/// O verbo sem o corte que "-lo" causa: "fazê" → "fazer".
fn restore(host: &str) -> String {
    let lower = host.to_lowercase();
    let irregular = [
        ("fá", "faz"),
        ("trá", "traz"),
        ("fi", "fiz"),
        ("qui", "quis"),
        ("pu", "pus"),
        ("di", "diz"),
        ("fê", "fez"),
    ];
    if let Some((_, full)) = irregular.iter().find(|(h, _)| *h == lower) {
        return with_case(full, host);
    }
    for (cut, full) in [
        ("á", "ar"),
        ("ê", "er"),
        ("í", "ir"),
        ("i", "ir"),
        ("ô", "ôr"),
        ("mo", "mos"),
    ] {
        if let Some(stem) = host.strip_suffix(cut) {
            return format!("{stem}{full}");
        }
    }
    host.to_string()
}

fn portuguese(s: &str, a: usize) -> Vec<Split> {
    let whole = || vec![word(s, a, a + s.len())];
    let lower = s.to_lowercase();
    if let Some((prep, rest)) = contraction(&lower) {
        let end = a + s.len();
        let rest = if s.chars().count() > 1 && s.chars().all(char::is_uppercase) {
            rest.to_uppercase()
        } else {
            rest
        };
        let parts = vec![word(&with_case(prep, s), a, end), word(&rest, a, end)];
        return match lower.as_str() {
            // "ele nos viu" ou "nos campos"; "eu consigo" ou "levou consigo".
            "nos" | "consigo" => vec![parts, whole()],
            _ => vec![parts],
        };
    }
    let pieces: Vec<&str> = s.split('-').collect();
    if let [host, rest @ ..] = &pieces[..]
        && host.chars().count() >= 2
        && host.chars().all(char::is_alphabetic)
        && !rest.is_empty()
    {
        let clitic = |p: &str| CLITICS.contains(&p.to_lowercase().as_str());
        // "dar-lhe-ei": o fim do verbo vem depois do pronome.
        const ENDINGS: &[&str] = &[
            "ei", "ás", "á", "emos", "eis", "ão", "ia", "ias", "íamos", "íeis", "iam",
        ];
        let split_verb = rest.len() == 2 && clitic(rest[0]) && ENDINGS.contains(&rest[1]);
        if split_verb || (rest.len() <= 2 && rest.iter().all(|p| clitic(p))) {
            let mut at = a + host.len() + 1;
            let mut form = host.to_string();
            if rest[0].to_lowercase().starts_with('l')
                && rest[0].len() <= 3
                && !rest[0].starts_with("lh")
            {
                form = restore(host);
            }
            let mut words = vec![word(&form, a, a + host.len())];
            for (i, piece) in rest.iter().enumerate() {
                let end = at + piece.len();
                if split_verb && i == 1 {
                    words[0].form.push_str(piece);
                } else {
                    let nasal =
                        host.ends_with(['m']) || host.ends_with("ão") || host.ends_with("õe");
                    let form = match *piece {
                        // "fizeram-no" = fizeram + o.
                        "no" if nasal => "o",
                        "na" if nasal => "a",
                        "nas" if nasal => "as",
                        "no" | "na" | "nas" => return vec![whole()],
                        p => p,
                    };
                    words.push(word(form, at, end));
                }
                at = end + 1;
            }
            return vec![words];
        }
    }
    vec![whole()]
}

fn english(sentence: &str, a: usize, b: usize, out: &mut Vec<Vec<Split>>) {
    let s = &sentence[a..b];
    let lower = s.to_lowercase().replace('’', "'");
    let two = |at: usize| vec![vec![word(&s[..at], a, a + at), word(&s[at..], a + at, b)]];
    for (joined, at) in [("cannot", 3), ("gonna", 3), ("wanna", 3), ("gotta", 3)] {
        if lower == joined {
            out.push(two(at));
            return;
        }
    }
    // Do fim para o começo; o apóstrofo curvo ocupa mais bytes.
    for ending in ["n't", "'s", "'re", "'ve", "'ll", "'d", "'m", "'"] {
        if lower.len() > ending.len() && lower.ends_with(ending) {
            let at = s
                .char_indices()
                .rev()
                .nth(ending.chars().count() - 1)
                .map_or(0, |(i, _)| i);
            if at > 0 {
                hyphens(sentence, a, a + at, out);
                out.push(single(sentence, a + at, b));
                return;
            }
        }
    }
    hyphens(sentence, a, b, out);
}

/// No inglês do treino, "well-known" são três palavras.
fn hyphens(sentence: &str, a: usize, b: usize, out: &mut Vec<Vec<Split>>) {
    let s = &sentence[a..b];
    let pieces: Vec<&str> = s.split('-').collect();
    let prefix = [
        "e", "co", "re", "non", "pre", "anti", "x", "t", "uh", "vice", "semi", "ex",
    ];
    let words = pieces
        .iter()
        .all(|p| !p.is_empty() && p.chars().all(char::is_alphanumeric))
        && pieces.iter().any(|p| p.chars().any(char::is_alphabetic));
    if pieces.len() < 2 || !words || prefix.contains(&pieces[0].to_lowercase().as_str()) {
        out.push(single(sentence, a, b));
        return;
    }
    let mut at = a;
    for (i, piece) in pieces.iter().enumerate() {
        if i > 0 {
            out.push(single(sentence, at, at + 1));
            at += 1;
        }
        out.push(single(sentence, at, at + piece.len()));
        at += piece.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forms(sentence: &str, lang: Lang) -> String {
        split(sentence, lang)
            .iter()
            .flat_map(|options| &options[0])
            .map(|w| w.form.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn punctuation() {
        for (text, want) in [
            ("Olá, mundo!", "Olá , mundo !"),
            ("(“Sim”, ele disse.)", "( “ Sim ” , ele disse . )"),
            ("O Sr. Silva chegou...", "O Sr. Silva chegou ..."),
            (
                "Custa R$ 1.500,50 ou R$20?!",
                "Custa R$ 1.500,50 ou R$ 20 ?!",
            ),
            ("Subiu 5,5% às 10h30.", "Subiu 5,5 % a as 10h30 ."),
            (
                "Veja www.exemplo.com.br/a, ok?",
                "Veja www.exemplo.com.br/a , ok ?",
            ),
            ("Leu,riu—e saiu.", "Leu , riu — e saiu ."),
            ("Caro aluno(a):", "Caro aluno(a) :"),
            ("Era 50 a.C. em J. Pessoa.", "Era 50 a.C. em J. Pessoa ."),
            ("  ", ""),
        ] {
            assert_eq!(forms(text, Lang::Pt), want);
        }
    }

    #[test]
    fn portuguese_contractions_and_pronouns() {
        for (text, want) in [
            ("No fim da rua", "Em o fim de a rua"),
            ("DA CASA", "DE A CASA"),
            ("à noite naquele bar", "a a noite em aquele bar"),
            ("num dia pelo menos", "em um dia por o menos"),
            ("quero fazê-lo", "quero fazer lo"),
            ("Comprá-las-ei", "Comprarei las"),
            ("Dar-lhe-ia", "Daria lhe"),
            ("fizeram-no", "fizeram o"),
            ("chama-se", "chama se"),
            ("vimo-los", "vimos los"),
            ("guarda-chuva", "guarda-chuva"),
            ("segunda-feira", "segunda-feira"),
            ("deu-me", "deu me"),
            ("nada, dado, nem nós", "nada , dado , nem nós"),
        ] {
            assert_eq!(forms(text, Lang::Pt), want);
        }
        let options = split("Ele nos viu", Lang::Pt)[1].clone();
        assert_eq!(options.len(), 2);
        assert_eq!(options[1][0].form, "nos");
    }

    #[test]
    fn english_short_forms() {
        for (text, want) in [
            ("I don't know.", "I do n't know ."),
            ("She’s John's friend", "She ’s John 's friend"),
            ("We cannot, I'll try", "We can not , I 'll try"),
            ("a well-known e-mail", "a well - known e-mail"),
            ("the students' books", "the students ' books"),
            ("I'm gonna go", "I 'm gon na go"),
        ] {
            assert_eq!(forms(text, Lang::En), want);
        }
    }

    #[test]
    fn spans_point_to_the_sentence() {
        let text = "“Não” pôde comprá-lo na “Água”…";
        for piece in split(text, Lang::Pt) {
            for w in piece.iter().flatten() {
                assert!(!text[w.start..w.end].contains(char::is_whitespace));
            }
        }
        let w = split("comprá-lo", Lang::Pt)[0][0].clone();
        assert_eq!((w[0].start, w[0].end), (0, 7));
        assert_eq!((w[1].start, w[1].end), (8, 10));
    }
}
