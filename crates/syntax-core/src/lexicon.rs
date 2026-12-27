//! O que a gramática escolar distingue e o modelo não: regência de verbos e
//! nomes, tipos de advérbio e de conjunção. Listas curtas, só do que é
//! frequente e seguro; o que não está aqui vira aviso de dúvida.

use lang_detect::Lang;

/// Verbos cujo complemento vem com preposição (objeto indireto).
const PT_INDIRECT: &[(&str, &[&str])] = &[
    ("acreditar", &["em"]),
    ("aderir", &["a"]),
    ("agradar", &["a"]),
    ("agradecer", &["a"]),
    ("aludir", &["a"]),
    ("ansiar", &["por"]),
    ("apaixonar", &["por"]),
    ("apelar", &["a", "para"]),
    ("arrepender", &["de"]),
    ("aspirar", &["a"]),
    ("assistir", &["a"]),
    ("atender", &["a"]),
    ("atribuir", &["a"]),
    ("caber", &["a"]),
    ("carecer", &["de"]),
    ("comunicar", &["a"]),
    ("concordar", &["com"]),
    ("confiar", &["em"]),
    ("consistir", &["em"]),
    ("contar", &["a", "para", "com"]),
    ("contribuir", &["com", "para"]),
    ("corresponder", &["a"]),
    ("crer", &["em"]),
    ("cuidar", &["de"]),
    ("dar", &["a", "para"]),
    ("dedicar", &["a"]),
    ("depender", &["de"]),
    ("desconfiar", &["de"]),
    ("desistir", &["de"]),
    ("devolver", &["a", "para"]),
    ("discordar", &["de"]),
    ("dizer", &["a", "para"]),
    ("duvidar", &["de"]),
    ("emprestar", &["a", "para"]),
    ("ensinar", &["a", "para"]),
    ("entregar", &["a", "para"]),
    ("enviar", &["a", "para"]),
    ("escrever", &["a", "para"]),
    ("esquecer", &["de"]),
    ("explicar", &["a", "para"]),
    ("falar", &["de", "sobre", "com", "a", "para"]),
    ("gostar", &["de"]),
    ("informar", &["a", "de", "sobre"]),
    ("insistir", &["em"]),
    ("interessar", &["por", "a"]),
    ("investir", &["em"]),
    ("lembrar", &["de"]),
    ("lidar", &["com"]),
    ("lutar", &["por"]),
    ("mostrar", &["a", "para"]),
    ("necessitar", &["de"]),
    ("obedecer", &["a"]),
    ("oferecer", &["a", "para"]),
    ("opor", &["a"]),
    ("optar", &["por"]),
    ("pagar", &["a", "para"]),
    ("participar", &["de"]),
    ("pedir", &["a", "para"]),
    ("pensar", &["em"]),
    ("perdoar", &["a"]),
    ("perguntar", &["a", "para", "por"]),
    ("pertencer", &["a"]),
    ("precisar", &["de"]),
    ("preocupar", &["com"]),
    ("proibir", &["a"]),
    ("prometer", &["a", "para"]),
    ("queixar", &["de"]),
    ("reclamar", &["de"]),
    ("recorrer", &["a"]),
    ("referir", &["a"]),
    ("renunciar", &["a"]),
    ("resistir", &["a"]),
    ("responder", &["a", "para"]),
    ("rir", &["de"]),
    ("simpatizar", &["com"]),
    ("sobreviver", &["a"]),
    ("sonhar", &["com"]),
    ("sorrir", &["para"]),
    ("suceder", &["a"]),
    ("telefonar", &["a", "para"]),
    ("torcer", &["por", "para"]),
    ("tratar", &["de"]),
    ("vender", &["a", "para"]),
    ("zombar", &["de"]),
];

/// Verbos de dar algo a alguém: com objeto direto, "para" + pessoa também
/// é objeto indireto ("comprou um livro para a irmã").
const PT_GIVE: &[&str] = &[
    "comprar",
    "trazer",
    "levar",
    "mandar",
    "deixar",
    "fazer",
    "passar",
    "apresentar",
    "transmitir",
    "conceder",
    "destinar",
    "doar",
    "exigir",
    "impor",
    "negar",
    "permitir",
    "propor",
    "revelar",
    "servir",
    "solicitar",
    "sugerir",
];

const EN_INDIRECT: &[(&str, &[&str])] = &[
    ("agree", &["with"]),
    ("apologize", &["for", "to"]),
    ("approve", &["of"]),
    ("ask", &["for"]),
    ("believe", &["in"]),
    ("belong", &["to"]),
    ("care", &["about", "for"]),
    ("complain", &["about", "to"]),
    ("consist", &["of"]),
    ("deal", &["with"]),
    ("depend", &["on"]),
    ("dream", &["about", "of"]),
    ("explain", &["to"]),
    ("give", &["to"]),
    ("hear", &["about", "from"]),
    ("laugh", &["at"]),
    ("lend", &["to"]),
    ("listen", &["to"]),
    ("look", &["at", "for", "after"]),
    ("offer", &["to"]),
    ("pay", &["for"]),
    ("rely", &["on"]),
    ("say", &["to"]),
    ("sell", &["to"]),
    ("send", &["to"]),
    ("show", &["to"]),
    ("speak", &["to", "about", "with"]),
    ("succeed", &["in"]),
    ("talk", &["to", "about", "with"]),
    ("tell", &["about"]),
    ("think", &["about", "of"]),
    ("wait", &["for"]),
    ("worry", &["about"]),
    ("write", &["to"]),
];

/// O verbo pede esta preposição?
pub fn takes_indirect(verb: &str, prep: &str, has_object: bool, lang: Lang) -> bool {
    let list = if lang == Lang::En {
        EN_INDIRECT
    } else {
        PT_INDIRECT
    };
    list.iter()
        .any(|(v, preps)| *v == verb && preps.contains(&prep))
        || (lang == Lang::Pt
            && has_object
            && matches!(prep, "a" | "para")
            && PT_GIVE.contains(&verb))
}

/// Nomes que pedem complemento: "medo de", "necessidade de".
const PT_NOUNS: &[(&str, &[&str])] = &[
    ("acesso", &["a"]),
    ("admiração", &["por"]),
    ("amor", &["a", "por"]),
    ("apego", &["a"]),
    ("apoio", &["a"]),
    ("atenção", &["a"]),
    ("ataque", &["a"]),
    ("aversão", &["a"]),
    ("busca", &["por", "de"]),
    ("capacidade", &["de"]),
    ("certeza", &["de"]),
    ("combate", &["a"]),
    ("confiança", &["em"]),
    ("crença", &["em"]),
    ("cuidado", &["com"]),
    ("desejo", &["de", "por"]),
    ("direito", &["a"]),
    ("dúvida", &["sobre", "de"]),
    ("esperança", &["de", "em"]),
    ("falta", &["de"]),
    ("fé", &["em"]),
    ("horror", &["a"]),
    ("incentivo", &["a"]),
    ("interesse", &["em", "por"]),
    ("medo", &["de"]),
    ("necessidade", &["de"]),
    ("obediência", &["a"]),
    ("ódio", &["a", "de"]),
    ("oposição", &["a"]),
    ("orgulho", &["de"]),
    ("ideia", &["de"]),
    ("referência", &["a"]),
    ("resistência", &["a"]),
    ("respeito", &["a", "por"]),
    ("saudade", &["de"]),
    ("vontade", &["de"]),
];

pub fn noun_takes(noun: &str, prep: &str) -> bool {
    PT_NOUNS
        .iter()
        .any(|(n, preps)| *n == noun && preps.contains(&prep))
}

/// Nomes de ação: "a construção da casa" é complemento, "a invenção do
/// cientista" é adjunto. Só o sentido decide.
pub fn is_action_noun(noun: &str) -> bool {
    ["ção", "são", "mento"].iter().any(|s| noun.ends_with(s)) && noun.chars().count() > 6
}

pub fn is_linking(verb: &str, lang: Lang) -> bool {
    match lang {
        Lang::En => [
            "be", "become", "seem", "look", "feel", "get", "stay", "remain", "appear", "sound",
            "taste", "smell", "turn", "grow", "keep",
        ]
        .contains(&verb),
        _ => [
            "ser",
            "estar",
            "ficar",
            "parecer",
            "permanecer",
            "continuar",
            "tornar",
            "virar",
            "andar",
            "viver",
            "acabar",
        ]
        .contains(&verb),
    }
}

/// Primeiro verbo de uma locução ("deve sair", "começou a chover").
pub fn is_semi_auxiliary(verb: &str, lang: Lang) -> bool {
    lang == Lang::Pt
        && [
            "poder",
            "dever",
            "ir",
            "vir",
            "ter",
            "haver",
            "estar",
            "começar",
            "continuar",
            "voltar",
            "acabar",
            "parar",
            "deixar",
            "costumar",
            "passar",
            "tornar",
            "ficar",
            "andar",
            "precisar",
            "querer",
            "conseguir",
            "chegar",
        ]
        .contains(&verb)
}

const WEATHER: &[&str] = &[
    "chover",
    "chovar",
    "nevar",
    "ventar",
    "trovejar",
    "relampejar",
    "anoitecer",
    "amanhecer",
    "entardecer",
    "garoar",
    "gear",
    "chuviscar",
];

/// Verbo sem sujeito: "chove", "há problemas", "faz dois anos".
pub fn is_impersonal(verb: &str, object: Option<&str>) -> bool {
    WEATHER.contains(&verb)
        || (verb == "haver" && object.is_some())
        || (verb == "fazer" && object.is_some_and(is_time))
}

const TIME: &[&str] = &[
    "ano",
    "mês",
    "dia",
    "hora",
    "minuto",
    "segundo",
    "semana",
    "século",
    "década",
    "noite",
    "manhã",
    "tarde",
    "madrugada",
    "época",
    "momento",
    "tempo",
    "vez",
    "segunda-feira",
    "terça-feira",
    "quarta-feira",
    "quinta-feira",
    "sexta-feira",
    "sábado",
    "domingo",
    "janeiro",
    "fevereiro",
    "março",
    "abril",
    "maio",
    "junho",
    "julho",
    "agosto",
    "setembro",
    "outubro",
    "novembro",
    "dezembro",
    "verão",
    "inverno",
    "outono",
    "primavera",
    "infância",
    "período",
    "fim",
    "início",
    "começo",
    "natal",
    "véspera",
    "frio",
    "calor",
    "year",
    "month",
    "day",
    "hour",
    "minute",
    "week",
    "century",
    "night",
    "morning",
    "afternoon",
    "evening",
    "time",
    "moment",
    "today",
    "tonight",
    "tomorrow",
    "yesterday",
    "weekend",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
    "summer",
    "winter",
    "spring",
    "autumn",
    "fall",
];

const PLACE: &[&str] = &[
    "casa",
    "rua",
    "cidade",
    "país",
    "escola",
    "lugar",
    "mundo",
    "parque",
    "praia",
    "quarto",
    "sala",
    "cozinha",
    "banheiro",
    "quintal",
    "jardim",
    "loja",
    "mercado",
    "hospital",
    "igreja",
    "praça",
    "cinema",
    "teatro",
    "restaurante",
    "trabalho",
    "escritório",
    "banco",
    "estação",
    "aeroporto",
    "caminho",
    "centro",
    "bairro",
    "estado",
    "região",
    "campo",
    "fazenda",
    "floresta",
    "rio",
    "mar",
    "mesa",
    "chão",
    "céu",
    "porta",
    "janela",
    "castelo",
    "prédio",
    "universidade",
    "hotel",
    "local",
    "biblioteca",
    "brasil",
    "home",
    "house",
    "street",
    "city",
    "country",
    "school",
    "place",
    "world",
    "park",
    "beach",
    "room",
    "kitchen",
    "garden",
    "store",
    "shop",
    "market",
    "church",
    "square",
    "theater",
    "restaurant",
    "work",
    "office",
    "bank",
    "station",
    "airport",
    "center",
    "town",
    "state",
    "field",
    "farm",
    "forest",
    "river",
    "sea",
    "table",
    "floor",
    "sky",
    "door",
    "window",
    "castle",
    "building",
    "university",
    "hotel",
    "library",
];

pub fn is_time(noun: &str) -> bool {
    TIME.contains(&noun.to_lowercase().as_str())
        || (noun.len() == 4 && noun.chars().all(|c| c.is_ascii_digit()))
}

/// Circunstância de um adjunto com preposição ou de um advérbio.
pub fn circumstance(word: &str, prep: Option<&str>) -> Option<&'static str> {
    let w = word.to_lowercase();
    let w = w.as_str();
    const LISTS: &[(&str, &[&str])] = &[
        (
            "negação",
            &[
                "não", "nem", "tampouco", "not", "n't", "n’t", "never", "nunca", "jamais",
            ],
        ),
        (
            "tempo",
            &[
                "hoje",
                "ontem",
                "amanhã",
                "agora",
                "já",
                "ainda",
                "sempre",
                "cedo",
                "tarde",
                "antes",
                "depois",
                "logo",
                "então",
                "antigamente",
                "atualmente",
                "anteontem",
                "recentemente",
                "finalmente",
                "enfim",
                "outrora",
                "breve",
                "now",
                "then",
                "always",
                "often",
                "sometimes",
                "soon",
                "already",
                "still",
                "yet",
                "early",
                "late",
                "ago",
                "again",
                "recently",
                "usually",
                "once",
                "before",
                "after",
            ],
        ),
        (
            "lugar",
            &[
                "aqui",
                "ali",
                "lá",
                "aí",
                "cá",
                "acolá",
                "perto",
                "longe",
                "dentro",
                "fora",
                "acima",
                "abaixo",
                "embora",
                "atrás",
                "adiante",
                "here",
                "there",
                "away",
                "out",
                "inside",
                "outside",
                "everywhere",
                "nearby",
                "abroad",
                "upstairs",
                "downstairs",
            ],
        ),
        (
            "intensidade",
            &[
                "muito",
                "pouco",
                "bastante",
                "mais",
                "menos",
                "tão",
                "tanto",
                "demais",
                "quase",
                "quão",
                "too",
                "very",
                "so",
                "quite",
                "really",
                "almost",
                "enough",
                "more",
                "less",
                "much",
                "extremely",
            ],
        ),
        (
            "dúvida",
            &[
                "talvez",
                "quiçá",
                "porventura",
                "possivelmente",
                "provavelmente",
                "maybe",
                "perhaps",
                "probably",
                "possibly",
            ],
        ),
        (
            "afirmação",
            &[
                "sim",
                "certamente",
                "realmente",
                "decerto",
                "yes",
                "certainly",
                "indeed",
                "surely",
            ],
        ),
        (
            "modo",
            &[
                "bem", "mal", "assim", "depressa", "devagar", "melhor", "pior", "well", "badly",
                "fast", "hard", "harder", "together", "better",
            ],
        ),
        (
            "inclusão ou exclusão",
            &[
                "só",
                "somente",
                "apenas",
                "até",
                "também",
                "inclusive",
                "only",
                "just",
                "also",
                "even",
            ],
        ),
    ];
    if prep.is_none()
        && let Some((kind, _)) = LISTS.iter().find(|(_, words)| words.contains(&w))
    {
        return Some(kind);
    }
    if is_time(w) {
        return Some("tempo");
    }
    if PLACE.contains(&w) {
        return Some("lugar");
    }
    match prep {
        None if w.ends_with("mente") || (w.ends_with("ly") && w.len() > 4) => Some("modo"),
        Some("durante" | "após" | "during" | "until" | "since") => Some("tempo"),
        Some("sob" | "under" | "behind" | "above" | "below" | "between" | "entre") => Some("lugar"),
        Some("sem" | "without") => Some("modo"),
        _ => None,
    }
}

/// Tipo de uma conjunção coordenativa.
pub fn coordination(word: &str) -> Option<&'static str> {
    Some(match word.to_lowercase().as_str() {
        "e" | "nem" | "and" | "nor" => "aditiva",
        "mas" | "porém" | "contudo" | "todavia" | "entretanto" | "but" | "yet" => "adversativa",
        "ou" | "or" => "alternativa",
        "logo" | "portanto" | "so" => "conclusiva",
        "pois" | "porque" => "explicativa",
        _ => return None,
    })
}

/// Tipo de uma oração adverbial pela conjunção (só as sem ambiguidade).
pub fn adverbial_clause(word: &str) -> Option<&'static str> {
    Some(match word.to_lowercase().as_str() {
        "quando" | "enquanto" | "when" | "while" | "until" | "after" | "before" | "whenever" => {
            "temporal"
        }
        "se" | "caso" | "if" | "unless" => "condicional",
        "porque" | "because" => "causal",
        "embora" | "conquanto" | "although" | "though" => "concessiva",
        "para" | "to" => "final",
        "conforme" | "segundo" | "consoante" => "conformativa",
        "than" => "comparativa",
        _ => return None,
    })
}

/// Palavras que o modelo chama de adjetivo e a escola, de pronome.
pub fn is_indefinite(lemma: &str) -> bool {
    [
        "muito", "pouco", "vário", "vários", "diverso", "diversos", "tanto", "quanto", "algum",
        "nenhum", "todo", "outro", "certo", "qualquer", "bastante", "mais", "menos", "many",
        "much", "few", "several", "more", "most", "other",
    ]
    .contains(&lemma)
}
