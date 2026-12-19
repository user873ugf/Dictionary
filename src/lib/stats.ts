// Cálculos da página Estatísticas.

/** Categorias de erro, na ordem fixa das cores. */
export const ERROR_CATEGORIES = [
  "spelling",
  "grammar",
  "punctuation",
  "typography",
  "confused_words",
  "style",
  "other",
] as const;

export type ErrorCategoryKey = (typeof ERROR_CATEGORIES)[number];

/** Categoria conhecida, ou "other". */
export function categoryKey(category: string | null): ErrorCategoryKey {
  return (ERROR_CATEGORIES as readonly string[]).includes(category ?? "")
    ? (category as ErrorCategoryKey)
    : "other";
}

export interface TrendBucket {
  start: number;
  days: number;
  total: number;
  parts: { category: ErrorCategoryKey; count: number }[];
}

/**
 * Períodos da tendência de erros, do primeiro ao atual, incluindo os vazios.
 * Os inícios são calculados como no Rust (`history-core`): meia-noite local
 * alinhada a múltiplos de `bucketDays` desde 1970.
 */
export function trendBuckets(
  points: { start: number; category: string; count: number }[],
  since: number,
  now: number,
  tzOffsetMin: number,
  bucketDays: number,
): TrendBucket[] {
  const size = bucketDays * 86_400_000;
  const off = tzOffsetMin * 60_000;
  const align = (t: number) => Math.floor((t + off) / size) * size - off;
  const byStart = new Map<number, Map<ErrorCategoryKey, number>>();
  for (const p of points) {
    const s = align(p.start);
    const cats = byStart.get(s) ?? new Map();
    const c = categoryKey(p.category);
    cats.set(c, (cats.get(c) ?? 0) + p.count);
    byStart.set(s, cats);
  }
  const first = Math.min(align(since), ...byStart.keys());
  const last = Math.max(align(now), ...byStart.keys());
  const out: TrendBucket[] = [];
  for (let s = first; s <= last && out.length < 400; s += size) {
    const cats = byStart.get(s);
    const parts = ERROR_CATEGORIES.filter((c) => cats?.has(c)).map((c) => ({
      category: c,
      count: cats!.get(c)!,
    }));
    out.push({ start: s, days: bucketDays, total: parts.reduce((n, p) => n + p.count, 0), parts });
  }
  return out;
}
