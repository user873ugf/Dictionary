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
