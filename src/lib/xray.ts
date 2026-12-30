// Aba Raio-X: tipos espelhados de `src-tauri/src/xray.rs` e do crate
// `syntax-core`, as cores de cada classe e função e a montagem do texto
// marcado.
import { invoke } from "@tauri-apps/api/core";
import type { MarkStyle } from "./underline";

export type XrayLanguage = "pt" | "en";

export type WordClass =
  | "noun"
  | "article"
  | "adjective"
  | "numeral"
  | "pronoun"
  | "verb"
  | "adverb"
  | "preposition"
  | "conjunction"
  | "interjection"
  | "particle"
  | "punctuation"
  | "other";

export type WordFunction =
  | "subject"
  | "verb"
  | "linking_verb"
  | "auxiliary_verb"
  | "direct_object"
  | "indirect_object"
  | "subject_predicative"
  | "object_predicative"
  | "agent_of_passive"
  | "nominal_complement"
  | "adnominal_adjunct"
  | "adverbial_adjunct"
  | "appositive"
  | "vocative"
  | "connective"
  | "verb_pronoun"
  | "expression"
  | "punctuation"
  | "other";

export interface XrayWord {
  form: string;
  lemma: string;
  /** Posição na frase, em UTF-16; as duas partes de "da" têm a mesma. */
  offset: number;
  length: number;
  class: WordClass;
  class_name: string;
  function: WordFunction;
  function_name: string;
  details: [string, string][];
  notes: string[];
  class_doubt: boolean;
  function_doubt: string | null;
  class_corrected: boolean;
  function_corrected: boolean;
  head: number | null;
  term: number | null;
}

export interface XrayTerm {
  function: WordFunction;
  name: string;
  words: number[];
  core: number;
}

export interface XraySentence {
  words: XrayWord[];
  terms: XrayTerm[];
}

export interface XrayPiece {
  offset: number;
  length: number;
  language: XrayLanguage;
}

export interface XrayPackage {
  language: XrayLanguage;
  installed: boolean;
  download_mb: number;
  disk_mb: number;
}

export interface XrayStatus {
  packages: XrayPackage[];
  installing: { language: XrayLanguage; done: number; total: number } | null;
  install_error: string | null;
}

export interface XrayCorrection {
  language: XrayLanguage;
  sentence: string;
  offset: number;
  part: number;
  class?: WordClass;
  function?: WordFunction;
}

export const xrayStatus = () => invoke<XrayStatus>("xray_status");
export const xrayInstall = (language: XrayLanguage) => invoke<void>("xray_install", { language });
export const xrayCancelInstall = () => invoke<void>("xray_cancel_install");
export const xrayUninstall = (language: XrayLanguage) => invoke<void>("xray_uninstall", { language });
export const xraySplit = (text: string, language: XrayLanguage | null) =>
  invoke<XrayPiece[]>("xray_split", { text, language });
export const xrayAnalyze = (language: XrayLanguage, sentences: string[]) =>
  invoke<XraySentence[]>("xray_analyze", { language, sentences });
export const xrayCorrect = (correction: XrayCorrection) => invoke<void>("xray_correct", { correction });

export function xrayLanguageName(language: XrayLanguage): string {
  return language === "pt" ? "português" : "inglês";
}

export type Layer = "class" | "function";

export interface Kind<T extends string = string> {
  id: T;
  label: string;
  color: string;
  /** Explicação curta, na legenda. */
  hint: string;
}

export const CLASSES: Kind<WordClass>[] = [
  { id: "noun", label: "Substantivo", color: "#1e88e5", hint: "Dá nome a seres, coisas, lugares e ideias." },
  { id: "article", label: "Artigo", color: "#00acc1", hint: "Vem antes do substantivo e o define ou não (o, um)." },
  { id: "adjective", label: "Adjetivo", color: "#43a047", hint: "Diz como é o substantivo." },
  { id: "numeral", label: "Numeral", color: "#6d4c41", hint: "Indica quantidade ou ordem." },
  { id: "pronoun", label: "Pronome", color: "#8e24aa", hint: "Substitui ou acompanha o substantivo." },
  { id: "verb", label: "Verbo", color: "#e53935", hint: "Indica ação, estado ou fenômeno." },
  { id: "adverb", label: "Advérbio", color: "#ef8f00", hint: "Dá uma circunstância: tempo, lugar, modo…" },
  { id: "preposition", label: "Preposição", color: "#546e7a", hint: "Liga duas palavras (de, em, para)." },
  { id: "conjunction", label: "Conjunção", color: "#d81b60", hint: "Liga orações ou termos iguais (e, mas, que)." },
  { id: "interjection", label: "Interjeição", color: "#c0a000", hint: "Mostra emoção (ah!, ufa!)." },
  { id: "particle", label: "Partícula", color: "#3949ab", hint: "Partículas do inglês (to, ’s)." },
  { id: "other", label: "Outra", color: "#757575", hint: "Símbolos e palavras sem classe definida." },
];

export const FUNCTIONS: Kind<WordFunction>[] = [
  { id: "subject", label: "Sujeito", color: "#1e88e5", hint: "De quem ou do que se fala." },
  { id: "verb", label: "Verbo", color: "#e53935", hint: "Centro do que se diz do sujeito." },
  { id: "linking_verb", label: "Verbo de ligação", color: "#ad1457", hint: "Liga o sujeito a uma característica." },
  { id: "auxiliary_verb", label: "Verbo auxiliar", color: "#ef6c6c", hint: "Acompanha o verbo principal." },
  { id: "direct_object", label: "Objeto direto", color: "#ef8f00", hint: "Completa o verbo sem preposição." },
  { id: "indirect_object", label: "Objeto indireto", color: "#c0a000", hint: "Completa o verbo com preposição." },
  { id: "subject_predicative", label: "Predicativo do sujeito", color: "#43a047", hint: "Característica do sujeito, ligada pelo verbo." },
  { id: "object_predicative", label: "Predicativo do objeto", color: "#7cb342", hint: "Característica do objeto, dada pelo verbo." },
  { id: "agent_of_passive", label: "Agente da passiva", color: "#00897b", hint: "Quem faz a ação na voz passiva." },
  { id: "nominal_complement", label: "Complemento nominal", color: "#6d4c41", hint: "Completa um nome, com preposição." },
  { id: "adnominal_adjunct", label: "Adjunto adnominal", color: "#00acc1", hint: "Acompanha e caracteriza um nome." },
  { id: "adverbial_adjunct", label: "Adjunto adverbial", color: "#8e24aa", hint: "Circunstância: tempo, lugar, modo…" },
  { id: "appositive", label: "Aposto", color: "#3949ab", hint: "Explica outro termo." },
  { id: "vocative", label: "Vocativo", color: "#d81b60", hint: "Chama alguém." },
  { id: "connective", label: "Conectivo", color: "#546e7a", hint: "Liga palavras e orações." },
  { id: "verb_pronoun", label: "Pronome ligado ao verbo", color: "#5e35b1", hint: "O “se” e parecidos." },
  { id: "expression", label: "Parte da expressão", color: "#8d8d3f", hint: "Forma uma expressão só com outra palavra." },
  { id: "other", label: "Outra", color: "#757575", hint: "Sem função definida." },
];

const FALLBACK: Kind = { id: "other", label: "Outra", color: "#757575", hint: "" };

export function kindInfo(layer: Layer, id: string): Kind {
  const list: Kind[] = layer === "class" ? CLASSES : FUNCTIONS;
  return list.find((k) => k.id === id) ?? FALLBACK;
}

/**
 * O que vale para uma palavra na camada mostrada. Com `whole`, a função é a
 * do termo inteiro ("O menino" é todo sujeito). `null`: sem marca.
 */
export function kindOf(sentence: XraySentence, index: number, layer: Layer, whole: boolean): string | null {
  const word = sentence.words[index];
  if (word.class === "punctuation") return null;
  if (layer === "class") return word.class;
  if (whole && word.term !== null) return sentence.terms[word.term].function;
  return word.function;
}

/** A mesma aparência das marcas do corretor; linha tracejada quando há dúvida. */
export function markStyle(color: string, doubt: boolean): MarkStyle {
  return {
    visible: true,
    color,
    line: doubt ? "dashed" : "straight",
    thickness: 3,
    line_opacity: 90,
    background: true,
    background_opacity: 15,
  };
}

/** Um trecho da frase: texto solto ou o que uma ou mais palavras ocupam. */
export interface XraySegment {
  start: number;
  text: string;
  /** Palavras do trecho; duas numa contração ("da" = de + a), nenhuma no texto solto. */
  words: number[];
}

/** Divide a frase em trechos clicáveis, na ordem. */
export function xraySegments(text: string, sentence: XraySentence): XraySegment[] {
  const out: XraySegment[] = [];
  let pos = 0;
  sentence.words.forEach((word, index) => {
    const last = out.at(-1);
    if (last && last.words.length > 0 && last.start === word.offset) {
      last.words.push(index);
      return;
    }
    // Posição estranha (não deve acontecer): não repete nem perde texto.
    if (word.offset < pos || word.length <= 0) return;
    if (word.offset > pos) out.push({ start: pos, text: text.slice(pos, word.offset), words: [] });
    const end = word.offset + word.length;
    out.push({ start: word.offset, text: text.slice(word.offset, end), words: [index] });
    pos = end;
  });
  if (pos < text.length) out.push({ start: pos, text: text.slice(pos), words: [] });
  return out;
}

/** Qual parte da contração é a palavra: em "da", 0 é "de" e 1 é "a". */
export function partOf(sentence: XraySentence, index: number): number {
  const { offset } = sentence.words[index];
  return sentence.words.slice(0, index).filter((w) => w.offset === offset).length;
}

/** O texto de um termo como aparece na frase ("para a irmã", "da escola"). */
export function termText(text: string, sentence: XraySentence, term: XrayTerm): string {
  const pieces: string[] = [];
  let i = 0;
  while (i < term.words.length) {
    const word = sentence.words[term.words[i]];
    const next = sentence.words[term.words[i + 1]];
    const whole = next !== undefined && next.offset === word.offset;
    pieces.push(whole ? text.slice(word.offset, word.offset + word.length) : word.form);
    i += whole ? 2 : 1;
  }
  return pieces.join(" ");
}

/** Quantas palavras (ou termos) há de cada tipo, para a legenda. */
export function countKinds(sentences: XraySentence[], layer: Layer, whole: boolean): Map<string, number> {
  const counts = new Map<string, number>();
  const add = (kind: string | null) => {
    if (kind !== null) counts.set(kind, (counts.get(kind) ?? 0) + 1);
  };
  for (const s of sentences) {
    if (layer === "function" && whole) for (const t of s.terms) add(t.function);
    else s.words.forEach((_, i) => add(kindOf(s, i, layer, whole)));
  }
  return counts;
}

/**
 * Junta as frases em lotes para analisar: até `size` seguidas do mesmo
 * idioma, para a tela ir se enchendo aos poucos.
 */
export function batches(pieces: XrayPiece[], size: number): number[][] {
  const out: number[][] = [];
  pieces.forEach((piece, i) => {
    const last = out.at(-1);
    if (last && last.length < size && pieces[last[0]].language === piece.language) last.push(i);
    else out.push([i]);
  });
  return out;
}
