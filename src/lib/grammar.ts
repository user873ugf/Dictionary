// Corretor de texto (função 3). Espelha `src-tauri/src/grammar.rs` e
// `crates/grammar-core/src/model.rs`, e tem as funções puras usadas pela aba
// Corrigir e pelo popup (trechos marcados, aplicar sugestões).
import { invoke } from "@tauri-apps/api/core";

export type Category =
  | "spelling"
  | "grammar"
  | "punctuation"
  | "typography"
  | "confused_words"
  | "style"
  | "other";

export interface GrammarIssue {
  /** Início e tamanho em unidades UTF-16, como as strings do JavaScript. */
  offset: number;
  length: number;
  error: string;
  message: string;
  short_message: string | null;
  replacements: string[];
  category: Category;
  category_name: string;
  rule_id: string;
  rule: string;
  issue_type: string;
  sentence: string;
  urls: string[];
  /** Variante em que o trecho foi verificado ("pt-BR"); cada frase tem a sua. */
  language: string;
}

/** Por que uma frase ficou com (ou sem) idioma. */
export type LangBasis = "only" | "detected" | "context" | "guess" | "too_short" | "uncertain";

/** Idioma de uma frase, quando o idioma foi detectado frase por frase. */
export interface LangSpan {
  offset: number;
  length: number;
  /** Variante usada; null: a frase não foi verificada. */
  language: string | null;
  basis: LangBasis;
  confidence: number;
}

export interface CheckResponse {
  language: string;
  language_name: string;
  detected: boolean;
  issues: GrammarIssue[];
  incomplete: boolean;
  /** Vazio quando o idioma foi escolhido. */
  spans: LangSpan[];
  elapsed_ms: number;
}

export interface LanguageInfo {
  name: string;
  code: string;
  long_code: string;
}

export type InstallStep = "download_java" | "download_language_tool" | "extract" | "done";

export interface InstallProgress {
  step: InstallStep;
  done: number;
  total: number | null;
}

export type GrammarPhase =
  | { state: "missing" }
  | { state: "stopped" }
  | { state: "starting" }
  | { state: "ready" }
  | { state: "failed"; error: string }
  | { state: "installing"; progress: InstallProgress | null };

export type GrammarStatus = GrammarPhase & {
  install: {
    root: string;
    server_jar: string;
    java: string | null;
    version: string | null;
  } | null;
  languages: LanguageInfo[];
  install_dir: string | null;
  download_mb: number;
  start_ms: number | null;
  install_error: string | null;
};

export interface DisabledRule {
  id: string;
  description: string;
}

export interface Personal {
  words: string[];
  disabled_rules: DisabledRule[];
}

export function grammarCheck(text: string, language: string | null = null): Promise<CheckResponse> {
  return invoke<CheckResponse>("grammar_check", { text, language });
}

export function grammarStatus(): Promise<GrammarStatus> {
  return invoke<GrammarStatus>("grammar_status");
}

export function grammarStart(): Promise<void> {
  return invoke("grammar_start");
}

export function grammarInstall(): Promise<void> {
  return invoke("grammar_install");
}

export function grammarCancelInstall(): Promise<void> {
  return invoke("grammar_cancel_install");
}

export function grammarUninstall(): Promise<void> {
  return invoke("grammar_uninstall");
}

export function grammarPersonal(): Promise<Personal> {
  return invoke<Personal>("grammar_personal");
}

export function grammarSetWord(word: string, on: boolean): Promise<Personal> {
  return invoke<Personal>("grammar_set_word", { word, on });
}

export function grammarSetRule(id: string, description: string, disabled: boolean): Promise<Personal> {
  return invoke<Personal>("grammar_set_rule", { id, description, disabled });
}

/** Onde o erro foi encontrado (o histórico também aceita outros valores). */
export type CorrectionOrigin = "popup" | "checker";

/** Abre a aba Corrigir da janela principal já verificando o texto. */
export function openCheck(text: string): Promise<void> {
  return invoke("open_check", { text });
}

// ---- Categorias ----

export interface CategoryInfo {
  id: Category;
  label: string;
  /** Explicação curta, para o filtro. */
  hint: string;
  color: string;
}

export const CATEGORIES: CategoryInfo[] = [
  { id: "spelling", label: "Ortografia", hint: "palavra escrita errado", color: "#e53935" },
  {
    id: "grammar",
    label: "Gramática",
    hint: "concordância, regência, crase, conjugação, artigos",
    color: "#ef8f00",
  },
  { id: "punctuation", label: "Pontuação", hint: "vírgulas e outros sinais", color: "#8e24aa" },
  {
    id: "typography",
    label: "Tipografia",
    hint: "espaços, aspas, travessão, maiúsculas",
    color: "#00897b",
  },
  {
    id: "confused_words",
    label: "Confusões",
    hint: "palavras que se confundem (mas/mais, there/their)",
    color: "#d81b60",
  },
  { id: "style", label: "Estilo", hint: "repetição, redundância, clareza", color: "#1e88e5" },
  { id: "other", label: "Outros", hint: "outras regras", color: "#757575" },
];

const BY_ID = new Map(CATEGORIES.map((c) => [c.id, c]));

export function categoryInfo(id: Category): CategoryInfo {
  return BY_ID.get(id) ?? BY_ID.get("other")!;
}

export function countByCategory(issues: GrammarIssue[]): Map<Category, number> {
  const counts = new Map<Category, number>();
  for (const i of issues) counts.set(i.category, (counts.get(i.category) ?? 0) + 1);
  return counts;
}

/** Nome curto da variante ("pt-BR" → "Português (Brasil)"). */
export function languageLabel(code: string): string {
  const known: Record<string, string> = {
    "pt-BR": "Português (Brasil)",
    "pt-PT": "Português (Portugal)",
    "pt-AO": "Português (Angola)",
    "pt-MZ": "Português (Moçambique)",
    pt: "Português",
    "en-US": "Inglês (EUA)",
    "en-GB": "Inglês (Reino Unido)",
    "en-CA": "Inglês (Canadá)",
    "en-AU": "Inglês (Austrália)",
    "en-NZ": "Inglês (Nova Zelândia)",
    "en-ZA": "Inglês (África do Sul)",
    en: "Inglês",
    "es": "Espanhol",
    "fr": "Francês",
    "de-DE": "Alemão (Alemanha)",
    "it": "Italiano",
  };
  return known[code] ?? code;
}

// ---- Idioma de cada frase ----

export const BASIS_LABELS: Record<LangBasis, string> = {
  only: "único idioma ligado",
  detected: "detectado",
  context: "pelas frases vizinhas",
  guess: "palpite (frase curta)",
  too_short: "curta demais, não verificada",
  uncertain: "idioma incerto, não verificada",
};

export interface LanguageCount {
  /** Variante ou null (frases não verificadas). */
  language: string | null;
  sentences: number;
}

/** Quantas frases de cada idioma (as não verificadas por último). */
export function languageSummary(spans: LangSpan[]): LanguageCount[] {
  const counts = new Map<string | null, number>();
  for (const s of spans) counts.set(s.language, (counts.get(s.language) ?? 0) + 1);
  return [...counts]
    .map(([language, sentences]) => ({ language, sentences }))
    .sort((a, b) => {
      if (a.language === null) return 1;
      if (b.language === null) return -1;
      return b.sentences - a.sentences;
    });
}

/** Desloca os trechos de idioma depois de uma troca no texto (aplicar sugestão). */
export function shiftSpans(spans: LangSpan[], at: number, removed: number, added: number): LangSpan[] {
  const delta = added - removed;
  if (delta === 0) return spans;
  return spans.map((s) => {
    if (s.offset >= at + removed) return { ...s, offset: s.offset + delta };
    if (s.offset + s.length >= at) return { ...s, length: Math.max(0, s.length + delta) };
    return s;
  });
}

// ---- Trechos e sugestões ----

/** Pedaço do texto: normal (`issue` nulo) ou marcado (índice em `issues`). */
export interface Segment {
  text: string;
  start: number;
  issue: number | null;
}

/**
 * Divide o texto em trechos normais e marcados. `visible` diz quais erros
 * mostrar (os filtros); erros sobrepostos a um anterior ficam de fora.
 */
export function segments(
  text: string,
  issues: GrammarIssue[],
  visible: (issue: GrammarIssue) => boolean = () => true,
): Segment[] {
  const order = issues
    .map((issue, index) => ({ issue, index }))
    .filter(({ issue }) => visible(issue) && issue.length > 0)
    .sort((a, b) => a.issue.offset - b.issue.offset || b.issue.length - a.issue.length);
  const out: Segment[] = [];
  let pos = 0;
  for (const { issue, index } of order) {
    const start = issue.offset;
    const end = Math.min(issue.offset + issue.length, text.length);
    if (start < pos || start >= text.length) continue;
    if (start > pos) out.push({ text: text.slice(pos, start), start: pos, issue: null });
    out.push({ text: text.slice(start, end), start, issue: index });
    pos = end;
  }
  if (pos < text.length) out.push({ text: text.slice(pos), start: pos, issue: null });
  return out;
}

function overlaps(a: GrammarIssue, b: GrammarIssue): boolean {
  return a.offset < b.offset + b.length && b.offset < a.offset + a.length;
}

/**
 * Troca o trecho do erro `index` pela sugestão. Devolve o texto novo e os
 * erros que continuam valendo: tira o aplicado e os que se sobrepunham a
 * ele, e desloca os seguintes.
 */
export function applyReplacement(
  text: string,
  issues: GrammarIssue[],
  index: number,
  replacement: string,
): { text: string; issues: GrammarIssue[] } {
  const target = issues[index];
  if (!target) return { text, issues };
  const end = target.offset + target.length;
  const next = text.slice(0, target.offset) + replacement + text.slice(end);
  const delta = replacement.length - target.length;
  const rest = issues
    .filter((issue, i) => i !== index && !overlaps(issue, target))
    .map((issue) => (issue.offset >= end ? { ...issue, offset: issue.offset + delta } : issue));
  return { text: next, issues: rest };
}

/** Tira um erro da lista (ignorar), sem mudar o texto. */
export function withoutIssue(issues: GrammarIssue[], index: number): GrammarIssue[] {
  return issues.filter((_, i) => i !== index);
}

/** Aplica a primeira sugestão de cada erro visível (do fim para o começo). */
export function applyAll(
  text: string,
  issues: GrammarIssue[],
  visible: (issue: GrammarIssue) => boolean = () => true,
): { text: string; issues: GrammarIssue[]; applied: { issue: GrammarIssue; replacement: string }[] } {
  let current = { text, issues };
  const applied: { issue: GrammarIssue; replacement: string }[] = [];
  for (;;) {
    // Sempre o último erro aplicável: os anteriores não se deslocam.
    let best = -1;
    current.issues.forEach((issue, i) => {
      if (!visible(issue) || issue.replacements.length === 0) return;
      if (best < 0 || issue.offset > current.issues[best].offset) best = i;
    });
    if (best < 0) break;
    const issue = current.issues[best];
    applied.push({ issue, replacement: issue.replacements[0] });
    current = applyReplacement(current.text, current.issues, best, issue.replacements[0]);
  }
  return { ...current, applied };
}
