// Ganchos de atividade: a aba Traduzir avisa aqui cada tradução feita, e
// quem quiser registrar (o histórico unificado, por exemplo) se inscreve
// com `onTranslation`. Assim as telas não dependem do histórico.
import type { Language } from "./api";

export interface TranslationActivity {
  /** Texto de origem (inteiro; quem grava decide se corta). */
  text: string;
  /** A tradução, ou `null` se falhou. */
  result: string | null;
  source: Language;
  target: Language;
  /** "translate_tab": digitado ou colado; "file": veio de um arquivo. */
  origin: "translate_tab" | "file";
  /** Nome do arquivo, quando `origin` é "file". */
  fileName?: string;
}

type Listener = (activity: TranslationActivity) => void;

const listeners = new Set<Listener>();

/** Inscreve `listener`; devolve a função que cancela a inscrição. */
export function onTranslation(listener: Listener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Avisa os inscritos. Um erro num deles não atrapalha os outros. */
export function notifyTranslation(activity: TranslationActivity): void {
  for (const listener of listeners) {
    try {
      listener(activity);
    } catch (e) {
      console.error("onTranslation:", e);
    }
  }
}
