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
