// Ajudas do painel bilíngue (fase 4), separadas do componente para testar.
import type { BilingualEntry, Example } from "./api";

const TAG_LABELS: Record<string, string> = {
  masculine: "m",
  feminine: "f",
  "masculine-feminine": "m/f",
  plural: "pl",
  Brazil: "BR",
  Portugal: "PT",
  colloquial: "coloq.",
  informal: "inform.",
  formal: "formal",
  slang: "gíria",
};

/** Marcas curtas de uma tradução ("feminine" → "f", "Brazil" → "BR"). */
export function tagLabels(tags: string[]): string[] {
  const out: string[] = [];
  for (const t of tags) {
    const label = TAG_LABELS[t];
    if (label && !out.includes(label)) out.push(label);
  }
  return out;
}

export interface PickedExample extends Example {
  /** A tradução que a frase ilustra. */
  word: string;
}

/**
 * Exemplos de um verbete, um por tradução, na ordem das traduções (a mais
 * frequente primeiro), até `max`. Se sobrar espaço, completa com o segundo
 * exemplo das primeiras traduções.
 */
export function pickExamples(entry: BilingualEntry, max: number): PickedExample[] {
  const out: PickedExample[] = [];
  const depth = Math.max(0, ...entry.translations.map((t) => t.examples.length));
  for (let round = 0; round < depth && out.length < max; round++) {
    for (const t of entry.translations) {
      const x = t.examples[round];
      if (!x) continue;
      if (out.some((o) => o.text === x.text)) continue;
      out.push({ ...x, word: t.word });
      if (out.length >= max) break;
    }
  }
  return out;
}
