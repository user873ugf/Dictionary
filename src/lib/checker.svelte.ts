// Uma sessão de correção: o texto, os erros encontrados e as ações sobre
// eles (aplicar, ignorar, dicionário pessoal). Usada pela aba Corrigir e
// pelo popup do atalho. Cada erro entra uma vez no histórico (com a
// sugestão aceita, quando houver), que alimenta as Estatísticas.
import { listen } from "@tauri-apps/api/event";
import { isTauri, recordCorrection, setCorrectionReplacement } from "./api";
import {
  applyAll,
  grammarPersonal,
  grammarStatus,
  type CorrectionOrigin,
  applyReplacement,
  grammarCheck,
  grammarSetRule,
  grammarSetWord,
  shiftSpans,
  withoutIssue,
  type LangSpan,
  type CheckResponse,
  type GrammarIssue,
  type GrammarStatus,
  type Personal,
} from "./grammar";

/** Estado do corretor e dicionário pessoal, iguais nas duas janelas. */
class GrammarInfo {
  status = $state<GrammarStatus | null>(null);
  personal = $state<Personal>({ words: [], disabled_rules: [] });
  #started = false;

  start() {
    if (this.#started || !isTauri()) return;
    this.#started = true;
    void grammarStatus().then((s) => (this.status = s));
    void grammarPersonal().then((p) => (this.personal = p));
    void listen<GrammarStatus>("grammar-status", (e) => (this.status = e.payload));
    void listen<Personal>("grammar-personal-changed", (e) => (this.personal = e.payload));
  }

  get ready(): boolean {
    return this.status?.state === "ready";
  }
}

export const grammarInfo = new GrammarInfo();

/** Mesmo erro na mesma frase conta uma vez por sessão. */
export function issueKey(issue: GrammarIssue): string {
  return `${issue.rule_id}\u0000${issue.error.toLowerCase()}\u0000${issue.sentence}`;
}

export class CheckSession {
  text = $state("");
  /** Texto a que `issues` se refere (difere de `text` enquanto o usuário digita). */
  checkedText = $state<string | null>(null);
  result = $state<CheckResponse | null>(null);
  issues = $state<GrammarIssue[]>([]);
  /** Idioma de cada frase de `checkedText` (com "Detectar idioma"). */
  spans = $state<LangSpan[]>([]);
  loading = $state(false);
  error = $state<string | null>(null);
  /** Índice do erro selecionado em `issues`. */
  selected = $state<number | null>(null);

  #origin: CorrectionOrigin;
  #seq = 0;
  /** Chave do erro → id no histórico (null: histórico desligado). */
  #recorded = new Map<string, number | null>();

  constructor(origin: CorrectionOrigin) {
    this.#origin = origin;
  }

  get stale(): boolean {
    return this.checkedText !== null && this.checkedText !== this.text;
  }

  /** Começa uma sessão nova com outro texto. */
  reset(text = "") {
    this.#seq++;
    this.text = text;
    this.checkedText = null;
    this.result = null;
    this.issues = [];
    this.spans = [];
    this.error = null;
    this.selected = null;
    this.loading = false;
    this.#recorded.clear();
  }

  /**
   * Verifica o texto atual. `record` guarda os erros no histórico (só nas
   * verificações pedidas pelo usuário, não nas automáticas enquanto digita,
   * que pegariam palavras pela metade).
   */
  async check(language: string | null, record: boolean): Promise<void> {
    const text = this.text;
    const seq = ++this.#seq;
    if (!text.trim()) {
      this.checkedText = null;
      this.result = null;
      this.issues = [];
      this.spans = [];
      return;
    }
    this.loading = true;
    this.error = null;
    try {
      const result = await grammarCheck(text, language);
      if (seq !== this.#seq) return;
      this.result = result;
      this.issues = result.issues;
      this.spans = result.spans ?? [];
      this.checkedText = text;
      this.selected = null;
      if (record) for (const issue of result.issues) void this.#record(issue, null);
    } catch (e) {
      if (seq === this.#seq) this.error = String(e);
    } finally {
      if (seq === this.#seq) this.loading = false;
    }
  }

  async #record(issue: GrammarIssue, replacement: string | null): Promise<void> {
    const key = issueKey(issue);
    if (this.#recorded.has(key)) {
      const id = this.#recorded.get(key);
      if (replacement !== null && id != null) {
        await setCorrectionReplacement(id, replacement).catch(() => {});
      }
      return;
    }
    // Marca antes de gravar, para não repetir se o usuário clicar rápido.
    this.#recorded.set(key, null);
    try {
      const id = await recordCorrection({
        language: issue.language || this.result?.language || "",
        category: issue.category,
        rule_id: issue.rule_id,
        rule: issue.rule,
        error: issue.error,
        context: issue.sentence,
        replacement,
        origin: this.#origin,
      });
      this.#recorded.set(key, id);
    } catch {
      this.#recorded.delete(key);
    }
  }

  /** Aplica uma sugestão e a registra no histórico. */
  replace(index: number, replacement: string) {
    const issue = this.issues[index];
    if (!issue || this.stale) return;
    const next = applyReplacement(this.text, this.issues, index, replacement);
    this.spans = shiftSpans(this.spans, issue.offset, issue.length, replacement.length);
    this.text = next.text;
    this.checkedText = next.text;
    this.issues = next.issues;
    this.selected = null;
    void this.#record(issue, replacement);
  }

  /** Aplica a primeira sugestão de todos os erros que passam no filtro. */
  replaceAll(visible: (issue: GrammarIssue) => boolean) {
    if (this.stale) return;
    const next = applyAll(this.text, this.issues, visible);
    for (const { issue, replacement } of next.applied) {
      this.spans = shiftSpans(this.spans, issue.offset, issue.length, replacement.length);
    }
    this.text = next.text;
    this.checkedText = next.text;
    this.issues = next.issues;
    this.selected = null;
    for (const { issue, replacement } of next.applied) void this.#record(issue, replacement);
  }

  /** Esconde o erro só nesta verificação. */
  ignore(index: number) {
    this.issues = withoutIssue(this.issues, index);
    this.selected = null;
  }

  /** Põe a palavra no dicionário pessoal e esconde os erros iguais. */
  async addWord(index: number) {
    const issue = this.issues[index];
    if (!issue) return;
    await grammarSetWord(issue.error, true);
    const key = issue.error.toLowerCase();
    this.issues = this.issues.filter(
      (i) => !(i.category === "spelling" && i.error.toLowerCase() === key),
    );
    this.selected = null;
  }

  /** Desliga a regra e esconde os erros dela. */
  async disableRule(index: number) {
    const issue = this.issues[index];
    if (!issue) return;
    await grammarSetRule(issue.rule_id, issue.rule || issue.message, true);
    this.issues = this.issues.filter((i) => i.rule_id !== issue.rule_id);
    this.selected = null;
  }
}
