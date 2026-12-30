// Estado da aba Raio-X: o texto, as frases já analisadas e as correções.
import { listen } from "@tauri-apps/api/event";
import { isTauri } from "./api";
import {
  batches,
  partOf,
  xrayAnalyze,
  xrayCorrect,
  xraySplit,
  xrayStatus,
  type WordClass,
  type WordFunction,
  type XrayLanguage,
  type XrayPiece,
  type XraySentence,
  type XrayStatus,
} from "./xray";

/** Frases por chamada: poucas, para o resultado aparecer aos poucos. */
const BATCH = 4;

export interface XrayRow extends XrayPiece {
  text: string;
  /** `null` enquanto não foi analisada. */
  result: XraySentence | null;
}

class XrayInfo {
  status = $state<XrayStatus | null>(null);
  #started = false;

  start() {
    if (this.#started || !isTauri()) return;
    this.#started = true;
    void xrayStatus().then((s) => (this.status = s));
    void listen<XrayStatus>("xray-status", (e) => (this.status = e.payload));
  }

  installed(language: XrayLanguage): boolean {
    return this.status?.packages.some((p) => p.language === language && p.installed) ?? false;
  }
}

export const xrayInfo = new XrayInfo();

export class XraySession {
  text = $state("");
  /** Texto a que `rows` se refere. */
  analyzed = $state<string | null>(null);
  rows = $state.raw<XrayRow[]>([]);
  running = $state(false);
  error = $state<string | null>(null);
  #run = 0;

  /** Frases que deu para analisar (o pacote do idioma está baixado). */
  get possible(): number {
    return this.rows.filter((r) => xrayInfo.installed(r.language)).length;
  }

  get done(): number {
    return this.rows.filter((r) => r.result !== null).length;
  }

  /** Idiomas do texto sem pacote baixado. */
  get missing(): XrayLanguage[] {
    return [...new Set(this.rows.map((r) => r.language))].filter((l) => !xrayInfo.installed(l));
  }

  async analyze(language: XrayLanguage | null) {
    const run = ++this.#run;
    const text = this.text;
    this.error = null;
    this.running = true;
    try {
      const pieces = await xraySplit(text, language);
      if (run !== this.#run) return;
      this.analyzed = text;
      this.rows = pieces.map((p) => ({
        ...p,
        text: text.slice(p.offset, p.offset + p.length),
        result: null,
      }));
      await this.#fill(run);
    } catch (e) {
      if (run === this.#run) this.error = String(e);
    } finally {
      if (run === this.#run) this.running = false;
    }
  }

  /** Analisa as frases que faltam (depois de Parar ou de baixar um pacote). */
  async resume() {
    const run = ++this.#run;
    this.error = null;
    this.running = true;
    try {
      await this.#fill(run);
    } catch (e) {
      if (run === this.#run) this.error = String(e);
    } finally {
      if (run === this.#run) this.running = false;
    }
  }

  async #fill(run: number) {
    const todo = this.rows
      .map((row, index) => ({ row, index }))
      .filter(({ row }) => row.result === null && xrayInfo.installed(row.language));
    for (const batch of batches(
      todo.map((t) => t.row),
      BATCH,
    )) {
      const items = batch.map((i) => todo[i]);
      const results = await xrayAnalyze(
        items[0].row.language,
        items.map((i) => i.row.text),
      );
      if (run !== this.#run) return;
      const rows = [...this.rows];
      items.forEach(({ row, index }, i) => (rows[index] = { ...row, result: results[i] }));
      this.rows = rows;
    }
  }

  stop() {
    this.#run++;
    this.running = false;
  }

  reset(text = "") {
    this.stop();
    this.text = text;
    this.analyzed = null;
    this.rows = [];
    this.error = null;
  }

  /**
   * Guarda o que a pessoa escolheu para uma palavra; `null` tira a correção
   * e volta ao que o analisador disse.
   */
  async correct(
    row: number,
    word: number,
    change: { class?: WordClass; function?: WordFunction } | null,
  ) {
    const { language, text, result } = this.rows[row];
    if (!result) return;
    const w = result.words[word];
    // O que já estava corrigido na mesma palavra continua valendo.
    const kept = {
      class: w.class_corrected ? w.class : undefined,
      function: w.function_corrected ? w.function : undefined,
    };
    await xrayCorrect({
      language,
      sentence: text,
      offset: w.offset,
      part: partOf(result, word),
      ...(change ? { ...kept, ...change } : {}),
    });
    const [updated] = await xrayAnalyze(language, [text]);
    // A mesma frase pode aparecer mais de uma vez no texto.
    this.rows = this.rows.map((r) =>
      r.language === language && r.text === text && r.result ? { ...r, result: updated } : r,
    );
  }
}
