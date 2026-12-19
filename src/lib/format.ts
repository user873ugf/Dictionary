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
