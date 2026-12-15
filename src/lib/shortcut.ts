// Gravação de atalhos: transforma um KeyboardEvent no formato de acelerador
// que o Rust entende ("CommandOrControl+Alt+T").

/** Só os campos do KeyboardEvent que importam (facilita os testes). */
export interface KeyLike {
  key: string;
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

const MODIFIER_CODES = new Set([
  "ControlLeft",
  "ControlRight",
  "AltLeft",
  "AltRight",
  "ShiftLeft",
  "ShiftRight",
  "MetaLeft",
  "MetaRight",
  "OSLeft",
  "OSRight",
]);

/** "KeyT" -> "T", "Digit1" -> "1"; o resto fica como está ("F8", "ArrowUp", "Space"). */
export function keyName(code: string): string {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  return code;
}

/**
 * Acelerador para a combinação pressionada, ou `null` enquanto só há
 * modificadores (o usuário ainda está montando o atalho).
 * Usa `code` (posição física) para não depender do layout do teclado.
 */
export function acceleratorFromEvent(e: KeyLike, os: string): string | null {
  if (!e.code || MODIFIER_CODES.has(e.code)) return null;
  const mac = os === "macos";
  const parts: string[] = [];
  if (mac) {
    if (e.metaKey) parts.push("CommandOrControl");
    if (e.ctrlKey) parts.push("Control");
  } else {
    if (e.ctrlKey) parts.push("CommandOrControl");
    if (e.metaKey) parts.push("Super");
  }
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  parts.push(keyName(e.code));
  return parts.join("+");
}

/** Prévia enquanto o usuário segura só os modificadores ("Ctrl+Alt+…"). */
export function modifiersPreview(e: KeyLike, os: string): string {
  const mac = os === "macos";
  const parts: string[] = [];
  if (e.ctrlKey) parts.push(mac ? "⌃" : "Ctrl");
  if (e.metaKey) parts.push(mac ? "⌘" : os === "windows" ? "Win" : "Super");
  if (e.altKey) parts.push(mac ? "⌥" : "Alt");
  if (e.shiftKey) parts.push(mac ? "⇧" : "Shift");
  return parts.length ? parts.join("+") + "+…" : "";
}
