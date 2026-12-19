// Monta as tabelas de conjugação a partir das formas do pacote (tabela
// `verb_forms`, com as tags do wiktextract).
//
// Português: as formas vêm da tabela "Conjugação" da edição portuguesa do
// Wiktionary, uma por pessoa e tempo. Inglês: a edição inglesa só traz as
// formas simples (goes, going, went, gone); os tempos compostos são
// montados com os auxiliares (will go, have gone, am going...).
import type { Conjugation, Language, VerbForm } from "./api";

export interface TenseRow {
  /** Pronome ("eu", "he/she/it"). */
  person: string;
  /** Forma; várias grafias separadas por " / ". Vazio se faltar. */
  form: string;
}

export interface Tense {
  title: string;
  /** Nome no outro idioma, para quem estuda ("Simple past"). */
  note?: string;
  rows: TenseRow[];
}

export interface Mood {
  title: string;
  tenses: Tense[];
}

export interface ConjugationView {
  lemma: string;
  language: Language;
  /** Formas nominais: infinitivo, gerúndio, particípio. */
  summary: { label: string; value: string }[];
  moods: Mood[];
  /** O pacote não tem a tabela completa (gerado antes desta versão). */
  incomplete: boolean;
}

/** Tags que marcam formas fora do uso normal. */
const MARGINAL = ["archaic", "obsolete", "dialectal", "nonstandard", "rare", "colloquial"];

function has(f: VerbForm, ...tags: string[]): boolean {
  return tags.every((t) => f.tags.includes(t));
}

function lacks(f: VerbForm, ...tags: string[]): boolean {
  return tags.every((t) => !f.tags.includes(t));
}

/** Junta as grafias diferentes, na ordem em que aparecem. */
function join(forms: VerbForm[]): string {
  return [...new Set(forms.map((f) => f.form))].join(" / ");
}

// ---------------------------------------------------------------- português

const PT_PERSONS: { label: string; tags: string[] }[] = [
  { label: "eu", tags: ["first-person", "singular"] },
  { label: "tu", tags: ["second-person", "singular"] },
  { label: "ele/ela", tags: ["third-person", "singular"] },
  { label: "nós", tags: ["first-person", "plural"] },
  { label: "vós", tags: ["second-person", "plural"] },
  { label: "eles/elas", tags: ["third-person", "plural"] },
];

interface TenseSpec {
  title: string;
  note?: string;
  require: string[];
  exclude?: string[];
}

const PT_MOODS: { title: string; tenses: TenseSpec[] }[] = [
  {
    title: "Indicativo",
    tenses: [
      { title: "Presente", require: ["indicative", "present"], exclude: ["future", "past"] },
      {
        title: "Pretérito perfeito",
        require: ["indicative", "past"],
        exclude: ["continuative", "future", "pluperfect"],
      },
      { title: "Pretérito imperfeito", require: ["indicative", "past", "continuative"] },
      { title: "Pretérito mais-que-perfeito", require: ["indicative", "pluperfect"] },
      { title: "Futuro do presente", require: ["indicative", "future", "present"] },
      { title: "Futuro do pretérito", require: ["indicative", "future", "past"] },
    ],
  },
  {
    title: "Subjuntivo",
    tenses: [
      { title: "Presente", require: ["subjunctive", "present"] },
      { title: "Pretérito imperfeito", require: ["subjunctive", "past"] },
      { title: "Futuro", require: ["subjunctive", "future"] },
    ],
  },
  {
    title: "Imperativo",
    tenses: [
      { title: "Afirmativo", require: ["imperative", "affirmative"] },
      { title: "Negativo", require: ["imperative", "negative"] },
    ],
  },
  {
    title: "Infinitivo pessoal",
    tenses: [{ title: "Infinitivo pessoal", require: ["personal", "infinitive"] }],
  },
];

function portuguese(c: Conjugation): ConjugationView {
  const forms = c.forms.filter((f) => lacks(f, ...MARGINAL) || f.tags.length === 0);
  const pick = (spec: TenseSpec, person: string[]) =>
    forms.filter(
      (f) =>
        has(f, ...spec.require, ...person) && (spec.exclude ?? []).every((t) => !f.tags.includes(t)),
    );

  const moods: Mood[] = [];
  for (const mood of PT_MOODS) {
    const tenses: Tense[] = [];
    for (const spec of mood.tenses) {
      const rows = PT_PERSONS.map((p) => ({ person: p.label, form: join(pick(spec, p.tags)) }));
      if (rows.some((r) => r.form !== "")) {
        // O imperativo não tem "eu": ficam só as pessoas que têm forma.
        tenses.push({
          title: spec.title,
          rows: mood.title === "Imperativo" ? rows.filter((r) => r.form !== "") : rows,
        });
      }
    }
    if (tenses.length > 0) {
      moods.push({ title: mood.title === tenses[0]?.title ? "" : mood.title, tenses });
    }
  }

  const gerund = join(forms.filter((f) => has(f, "gerund")));
  const participle = join(forms.filter((f) => has(f, "participle")));
  const summary = [{ label: "Infinitivo", value: c.lemma }];
  if (gerund) summary.push({ label: "Gerúndio", value: gerund });
  if (participle) summary.push({ label: "Particípio", value: participle });
  return {
    lemma: c.lemma,
    language: c.language,
    summary,
    moods,
    incomplete: !c.complete,
  };
}

// ------------------------------------------------------------------- inglês

const EN_PERSONS = ["I", "you", "he/she/it", "we", "you", "they"];

interface EnglishParts {
  base: string;
  third: string;
  past: string;
  presentParticiple: string;
  pastParticiple: string;
}

/** As formas simples do verbo inglês; as que faltarem ficam vazias. */
export function englishParts(c: Conjugation): EnglishParts {
  const forms = c.forms.filter((f) => lacks(f, ...MARGINAL));
  return {
    base: c.lemma,
    third: join(forms.filter((f) => has(f, "present", "third-person", "singular"))),
    past: join(forms.filter((f) => has(f, "past") && lacks(f, "participle"))),
    presentParticiple: join(forms.filter((f) => has(f, "participle", "present"))),
    pastParticiple: join(forms.filter((f) => has(f, "participle", "past"))),
  };
}

function rows(make: (i: number) => string): TenseRow[] {
  return EN_PERSONS.map((person, i) => ({ person, form: make(i) }));
}

function english(c: Conjugation): ConjugationView {
  const p = englishParts(c);
  const isBe = c.lemma === "be";
  // Formas que o pacote não trouxe (comuns no pacote antigo, que não guarda
  // formas iguais ao infinitivo, como o passado de "put"): os tempos que
  // dependem delas não aparecem.
  const third = p.third;
  const be = (i: number) => (i === 0 ? "am" : i === 2 ? "is" : "are");
  const was = (i: number) => (i === 0 || i === 2 ? "was" : "were");
  const have = (i: number) => (i === 2 ? "has" : "have");
  const present = (i: number) => (isBe ? be(i) : i === 2 ? third : p.base);
  const past = (i: number) => (isBe ? was(i) : p.past);

  const tenses: Tense[] = [];
  const add = (title: string, note: string, needs: string[], make: (i: number) => string) => {
    if (needs.every((n) => n !== "")) tenses.push({ title, note, rows: rows(make) });
  };
  add("Presente", "Simple present", isBe ? [] : [third], present);
  add("Passado", "Simple past", isBe ? [] : [p.past], past);
  add("Futuro", "Simple future", [], (_) => `will ${p.base}`);
  add("Condicional", "Conditional", [], (_) => `would ${p.base}`);
  add("Presente contínuo", "Present continuous", [p.presentParticiple], (i) => `${be(i)} ${p.presentParticiple}`);
  add("Passado contínuo", "Past continuous", [p.presentParticiple], (i) => `${was(i)} ${p.presentParticiple}`);
  add("Futuro contínuo", "Future continuous", [p.presentParticiple], (_) => `will be ${p.presentParticiple}`);
  add("Presente perfeito", "Present perfect", [p.pastParticiple], (i) => `${have(i)} ${p.pastParticiple}`);
  add("Passado perfeito", "Past perfect", [p.pastParticiple], (_) => `had ${p.pastParticiple}`);
  add("Futuro perfeito", "Future perfect", [p.pastParticiple], (_) => `will have ${p.pastParticiple}`);
  add(
    "Presente perfeito contínuo",
    "Present perfect continuous",
    [p.presentParticiple],
    (i) => `${have(i)} been ${p.presentParticiple}`,
  );
  add(
    "Condicional perfeito",
    "Conditional perfect",
    [p.pastParticiple],
    (_) => `would have ${p.pastParticiple}`,
  );

  const imperative: Tense = {
    title: "Imperativo",
    note: "Imperative",
    rows: [
      { person: "you", form: p.base },
      { person: "we", form: `let's ${p.base}` },
      { person: "you (negativo)", form: isBe ? "don't be" : `don't ${p.base}` },
    ],
  };

  const summary = [{ label: "Infinitivo", value: `to ${p.base}` }];
  if (p.past) summary.push({ label: "Passado", value: p.past });
  if (p.pastParticiple) summary.push({ label: "Particípio", value: p.pastParticiple });
  if (p.presentParticiple) summary.push({ label: "Gerúndio", value: p.presentParticiple });
  if (p.third) summary.push({ label: "3ª pessoa", value: p.third });

  return {
    lemma: c.lemma,
    language: c.language,
    summary,
    moods: [
      { title: "Tempos simples", tenses: tenses.slice(0, 4) },
      { title: "Tempos compostos", tenses: tenses.slice(4) },
      { title: "", tenses: [imperative] },
    ].filter((m) => m.tenses.length > 0),
    incomplete: !c.complete || (!isBe && (!p.past || !p.pastParticiple || !p.third)),
  };
}

/** As tabelas de conjugação do verbo, ou `null` se não houver o que mostrar. */
export function conjugationView(c: Conjugation | null): ConjugationView | null {
  if (!c || c.forms.length === 0) return null;
  const view = c.language === "pt" ? portuguese(c) : english(c);
  return view.moods.length > 0 ? view : null;
}
