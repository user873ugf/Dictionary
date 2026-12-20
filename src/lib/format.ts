// Formatação de textos para a interface.

/** "CommandOrControl+Alt+T" -> "Ctrl+Alt+T" (ou "⌘+⌥+T" no macOS). */
export function formatShortcut(accelerator: string, os: string): string {
  const mac = os === "macos";
  return accelerator
    .split("+")
    .map((key) => {
      switch (key) {
        case "CommandOrControl":
        case "CmdOrCtrl":
          return mac ? "⌘" : "Ctrl";
        case "Control":
        case "Ctrl":
          return mac ? "⌃" : "Ctrl";
        case "Super":
        case "Command":
        case "Cmd":
          return mac ? "⌘" : os === "windows" ? "Win" : "Super";
        case "Alt":
        case "Option":
          return mac ? "⌥" : "Alt";
        case "Shift":
          return mac ? "⇧" : "Shift";
        default:
          return key;
      }
    })
    .join("+");
}

/** Nome do arquivo de um pacote, igual ao `DictionaryPack::file_name` do Rust. */
export function packFileName(pack: { source: string; target: string }): string {
  return pack.source === pack.target
    ? `${pack.source}.sqlite`
    : `${pack.source}-${pack.target}.sqlite`;
}

const KIND_LABELS = {
  empty: "Digite algo",
  lookup: "Consultar no dicionário",
  sentence: "Traduzir como frase",
} as const;

export function queryKindLabel(kind: keyof typeof KIND_LABELS): string {
  return KIND_LABELS[kind];
}

const METHOD_LABELS: Record<string, string> = {
  ui_automation: "lido via UI Automation",
  clipboard: "lido via Ctrl+C",
  primary_selection: "lido da seleção primária",
};

/** Como o texto foi lido, para o rodapé do popup. */
export function methodLabel(method: string | null): string {
  return method ? (METHOD_LABELS[method] ?? method) : "";
}

const LANGUAGE_NAMES: Record<string, string> = { pt: "Português", en: "Inglês" };

export function languageName(code: string): string {
  return LANGUAGE_NAMES[code] ?? code;
}

// Classes gramaticais do wiktextract (edição inglesa); a edição portuguesa
// também traz `pos_title` ("Verbo"), que tem preferência quando existe.
const POS_NAMES: Record<string, string> = {
  noun: "substantivo",
  verb: "verbo",
  adj: "adjetivo",
  adv: "advérbio",
  pron: "pronome",
  prep: "preposição",
  conj: "conjunção",
  intj: "interjeição",
  det: "determinante",
  article: "artigo",
  num: "numeral",
  particle: "partícula",
  phrase: "expressão",
  prep_phrase: "locução prepositiva",
  proverb: "provérbio",
  prefix: "prefixo",
  suffix: "sufixo",
  contraction: "contração",
  abbrev: "abreviação",
};

export function posLabel(pos: string, posTitle?: string | null, language?: string): string {
  if (posTitle && language === "pt") return posTitle.toLowerCase();
  return POS_NAMES[pos] ?? pos;
}

/** "1,2 ms" a partir de microssegundos. */
export function formatMicros(us: number): string {
  const ms = us / 1000;
  return `${ms < 10 ? ms.toFixed(1).replace(".", ",") : Math.round(ms)} ms`;
}

/** "850 ms" ou "1,2 s". */
export function formatMillis(ms: number): string {
  return ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(1).replace(".", ",")} s`;
}

/** "Inglês → Português". */
export function pairLabel(source: string, target: string): string {
  return `${languageName(source)} → ${languageName(target)}`;
}

/** Pasta do modelo de tradução, igual ao `LanguagePair::model_dir` do Rust. */
export function modelDirName(source: string, target: string): string {
  return `opus-mt-${source}-${target}`;
}

/** Chave de histórico e favoritos, igual ao `library::key` do Rust. */
export function libraryKey(text: string): string {
  return text.trim().split(/\s+/).join(" ").toLowerCase();
}

/** Dia mais curto possível: "Hoje", "Ontem", "terça-feira", "12 de dezembro" ou "12/12/2025". */
export function dayLabel(at: number, now: number = Date.now()): string {
  const day = new Date(at);
  const today = new Date(now);
  const start = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const days = Math.round((start(today) - start(day)) / 86_400_000);
  if (days <= 0) return "Hoje";
  if (days === 1) return "Ontem";
  if (days < 7) return day.toLocaleDateString("pt-BR", { weekday: "long" });
  if (day.getFullYear() === today.getFullYear()) {
    return day.toLocaleDateString("pt-BR", { day: "numeric", month: "long" });
  }
  return day.toLocaleDateString("pt-BR");
}

/** "14:05". */
export function timeLabel(at: number): string {
  const d = new Date(at);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** Agrupa itens (já em ordem, do mais novo ao mais velho) pelo dia. */
export function groupByDay<T>(
  items: T[],
  at: (item: T) => number,
  now: number = Date.now(),
): { day: string; items: T[] }[] {
  const groups: { day: string; items: T[] }[] = [];
  for (const item of items) {
    const day = dayLabel(at(item), now);
    const last = groups[groups.length - 1];
    if (last && last.day === day) last.items.push(item);
    else groups.push({ day, items: [item] });
  }
  return groups;
}

/**
 * Palavras de uma frase para consultar uma a uma, sem repetir e sem
 * pontuação nem números: "I went home, home." -> ["I", "went", "home"].
 * Mantém apóstrofos e hífens de dentro da palavra ("don't", "guarda-chuva").
 */
export function sentenceWords(text: string): string[] {
  const words = text.match(/\p{L}+(?:['’-]\p{L}+)*/gu) ?? [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const w of words) {
    const word = w.replace(/’/g, "'");
    const key = word.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(word);
  }
  return out;
}

// ---- Histórico e estatísticas ----

const HISTORY_KIND_LABELS: Record<string, string> = {
  lookup: "Dicionário",
  translation: "Tradução",
  correction: "Correção",
};

export function historyKindLabel(kind: string): string {
  return HISTORY_KIND_LABELS[kind] ?? kind;
}

const ORIGIN_LABELS: Record<string, string> = {
  popup: "atalho",
  main: "busca",
  translate_tab: "Traduzir",
  file: "arquivo",
  checker: "Corrigir",
  global: "PC inteiro",
};

export function originLabel(origin: string): string {
  return ORIGIN_LABELS[origin] ?? origin;
}

// Categorias de erro do corretor (agrupadas a partir das do LanguageTool).
const ERROR_CATEGORY_LABELS: Record<string, string> = {
  spelling: "Ortografia",
  grammar: "Gramática",
  punctuation: "Pontuação",
  typography: "Tipografia",
  confused_words: "Palavras confundidas",
  style: "Estilo",
  other: "Outros",
};

export function errorCategoryLabel(category: string | null): string {
  return ERROR_CATEGORY_LABELS[category ?? "other"] ?? category ?? "Outros";
}

/** Buscas e traduções recentes, sem repetir o texto e sem correções. */
export function recentSearches<T extends { text: string; kind: string }>(
  history: T[],
  limit: number,
): T[] {
  const seen = new Set<string>();
  const out: T[] = [];
  for (const h of history) {
    if (h.kind === "correction") continue;
    const k = libraryKey(h.text);
    if (seen.has(k)) continue;
    seen.add(k);
    out.push(h);
    if (out.length === limit) break;
  }
  return out;
}

/** "12%" de uma parte do total (0 se o total for 0). */
export function percent(part: number, total: number): string {
  return `${total > 0 ? Math.round((part / total) * 100) : 0}%`;
}

/** Início do período "últimos N dias" (meia-noite local), ou `null` para tudo. */
export function periodStart(days: number | null, now: number = Date.now()): number | null {
  if (days === null) return null;
  const d = new Date(now);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() - (days - 1)).getTime();
}
