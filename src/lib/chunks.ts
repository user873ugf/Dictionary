// Divide um texto longo (um arquivo inteiro) em pedaços para o tradutor,
// para mostrar o progresso e poder parar no meio. Os pedaços terminam em
// fim de parágrafo (ou de frase, num parágrafo enorme) e o que separa um do
// outro (quebras de linha, espaços) é devolvido intacto.

export interface Chunk {
  /** O texto a traduzir, sem espaços nas pontas. */
  text: string;
  /** O que vem antes do texto no original (quebras de linha, espaços). */
  before: string;
  /** O que vem depois. */
  after: string;
}

/** Tamanho alvo de cada pedaço, em caracteres. */
export const CHUNK_CHARS = 1200;

/** Divide `text` nas posições em que `re` casa, mantendo o separador. */
function splitKeep(text: string, re: RegExp): string[] {
  const out: string[] = [];
  let last = 0;
  for (const m of text.matchAll(re)) {
    const end = (m.index ?? 0) + m[0].length;
    out.push(text.slice(last, end));
    last = end;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

/** Pedaços de até `max` caracteres (um parágrafo ou frase maior fica inteiro). */
export function chunkText(text: string, max = CHUNK_CHARS): Chunk[] {
  // Parágrafos (com a quebra de linha no fim) e, nos grandes, frases.
  const pieces = splitKeep(text, /\n+/g).flatMap((p) =>
    p.length > max ? splitKeep(p, /(?<=[.!?…;])\s+/g) : [p],
  );
  const groups: string[] = [];
  let current = "";
  for (const piece of pieces) {
    if (current.length > 0 && current.length + piece.length > max) {
      groups.push(current);
      current = "";
    }
    current += piece;
  }
  if (current.length > 0) groups.push(current);

  return groups
    .map((g) => {
      const text = g.trim();
      const start = g.indexOf(text);
      return {
        text,
        before: g.slice(0, start),
        after: g.slice(start + text.length),
      };
    })
    .filter((c, i, all) => c.text.length > 0 || (i === all.length - 1 && all.length === 1));
}

/** Junta as traduções dos pedaços com os separadores originais. */
export function joinChunks(chunks: Chunk[], translations: string[]): string {
  return chunks.map((c, i) => c.before + (translations[i] ?? "") + c.after).join("");
}
