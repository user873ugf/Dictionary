// Ajudas da exportação para flashcards (puras, testadas no Vitest).
import type { Card, CardSource } from "./api";

export const SOURCES: { source: CardSource; label: string }[] = [
  { source: "lookups", label: "Palavras buscadas" },
  { source: "translations", label: "Traduções" },
  { source: "favorites", label: "Favoritos" },
  { source: "errors", label: "Erros do corretor" },
];

export function sourceLabel(source: CardSource): string {
  return SOURCES.find((s) => s.source === source)?.label ?? "Manual";
}

/** "Flashcards 19-12-2026", nome padrão do arquivo (e do baralho no Anki). */
export function defaultFileName(now: Date = new Date()): string {
  const dd = String(now.getDate()).padStart(2, "0");
  const mm = String(now.getMonth() + 1).padStart(2, "0");
  return `Flashcards ${dd}-${mm}-${now.getFullYear()}`;
}

/** Os cartões marcados, na ordem da prévia. */
export function pickCards(cards: Card[], excluded: Set<number>): Card[] {
  return cards.filter((_, i) => !excluded.has(i));
}

/** "12 cartões (3 itens sem verso ficaram de fora)". */
export function summary(total: number, skipped: number): string {
  const cards = total === 1 ? "1 cartão" : `${total} cartões`;
  if (skipped === 0) return cards;
  const items = skipped === 1 ? "1 item sem verso ficou" : `${skipped} itens sem verso ficaram`;
  return `${cards} (${items} de fora)`;
}

/** Nome do arquivo no caminho salvo, para a mensagem. */
export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}
