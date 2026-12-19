// Gravação no histórico do que o popup e a busca mostram.
import { recordHistory, type HistoryKind, type Origin } from "./api";

export type ShownTab = "translation" | "dictionary";

/** Frases contam como tradução; palavras, conforme a aba aberta. */
export function historyKind(kind: "lookup" | "sentence", tab: ShownTab): HistoryKind {
  return kind === "sentence" || tab === "translation" ? "translation" : "lookup";
}

/**
 * Grava o texto mostrado uma vez por aba: abrir "went" na Tradução e depois
 * trocar para Dicionário conta uma tradução e uma consulta; trocar de volta
 * não conta de novo.
 */
export class ShownRecorder {
  #seen = new Set<string>();
  #text = "";
  constructor(
    private origin: Origin,
    private send: typeof recordHistory = recordHistory,
  ) {}

  /** Nova consulta: o mesmo texto volta a contar. */
  reset() {
    this.#seen.clear();
    this.#text = "";
  }

  /** Já mostrado (voltar com ←): não conta de novo. */
  mark(text: string, kind: "lookup" | "sentence", tab: ShownTab) {
    this.#switch(text);
    this.#seen.add(historyKind(kind, tab));
  }

  record(text: string, kind: "lookup" | "sentence", tab: ShownTab) {
    this.#switch(text);
    const k = historyKind(kind, tab);
    if (this.#seen.has(k)) return;
    this.#seen.add(k);
    void this.send(text, this.origin, k);
  }

  #switch(text: string) {
    if (text !== this.#text) {
      this.#seen.clear();
      this.#text = text;
    }
  }
}
