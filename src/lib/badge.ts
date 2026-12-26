// Aparência do selo "N erros" do corretor no PC inteiro. Espelha `BadgeStyle`
// em `src-tauri/src/settings.rs`; a prévia usa as mesmas cores e medidas de
// `src-tauri/src/marks.rs` e do plugin do Hyprland.

export interface BadgeStyle {
  visible: boolean;
  /** Usar a cor do tipo do primeiro erro, em vez de `color`. */
  auto_color: boolean;
  /** Cor em `#rrggbb`. */
  color: string;
  fill: "tinted" | "solid" | "dark";
  border: boolean;
  /** Opacidade do selo todo, de 20 a 100. */
  opacity: number;
  /** Altura em pixels (18 a 40). */
  size: number;
  shape: "pill" | "rounded" | "square";
  content: "full" | "number" | "dot";
  position: "auto" | "inside" | "above" | "below" | "beside";
}

type Options<K extends keyof BadgeStyle> = { id: BadgeStyle[K]; label: string }[];

export const FILLS: Options<"fill"> = [
  { id: "tinted", label: "Claro" },
  { id: "solid", label: "Colorido" },
  { id: "dark", label: "Escuro" },
];

export const SHAPES: Options<"shape"> = [
  { id: "pill", label: "Pílula" },
  { id: "rounded", label: "Cantos arredondados" },
  { id: "square", label: "Cantos retos" },
];

export const CONTENTS: Options<"content"> = [
  { id: "full", label: "Número e palavra" },
  { id: "number", label: "Só o número" },
  { id: "dot", label: "Só a bolinha" },
];

export const POSITIONS: Options<"position"> = [
  { id: "auto", label: "Automático" },
  { id: "inside", label: "Dentro da caixa" },
  { id: "above", label: "Acima da caixa" },
  { id: "below", label: "Abaixo da caixa" },
  { id: "beside", label: "Ao lado da caixa" },
];

export function defaultBadge(): BadgeStyle {
  return {
    visible: true,
    auto_color: true,
    color: "#e53935",
    fill: "tinted",
    border: true,
    opacity: 100,
    size: 28,
    shape: "pill",
    content: "full",
    position: "auto",
  };
}

const LIGHT = "#ffffff";
const DARK = "#212121";

function channels(hex: string): number[] {
  const n = parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** `percent` de `a` por cima de `b`. */
function mix(a: string, b: string, percent: number): string {
  const under = channels(b);
  const mixed = channels(a).map((c, i) =>
    Math.floor((c * percent + under[i] * (100 - percent) + 50) / 100),
  );
  return `#${mixed.map((c) => c.toString(16).padStart(2, "0")).join("")}`;
}

function isLight(color: string): boolean {
  const [r, g, b] = channels(color);
  return r * 299 + g * 587 + b * 114 > 160 * 1000;
}

export interface BadgeColors {
  dot: string;
  background: string;
  border: string;
  text: string;
}

/** Cores do selo. `errorColor` é a do tipo do primeiro erro. */
export function badgeColors(style: BadgeStyle, errorColor: string): BadgeColors {
  const accent = style.auto_color ? errorColor : style.color;
  let colors: BadgeColors;
  if (style.fill === "solid") {
    const text = isLight(accent) ? DARK : LIGHT;
    colors = { dot: text, background: accent, border: mix(DARK, accent, 35), text };
  } else {
    const dark = style.fill === "dark";
    const background = dark ? DARK : mix(accent, LIGHT, 14);
    colors = {
      dot: accent,
      background,
      border: mix(accent, background, 70),
      text: dark ? LIGHT : DARK,
    };
  }
  return style.border ? colors : { ...colors, border: colors.background };
}

export function badgeLabel(style: BadgeStyle, count: number): string {
  const number = count > 99 ? "99+" : String(count);
  if (style.content === "dot") return "";
  if (style.content === "number") return number;
  return `${number} ${count === 1 ? "erro" : "erros"}`;
}

/** Tamanho e canto do selo, em pixels. */
export function badgeBox(
  style: BadgeStyle,
  count: number,
): { width: number; height: number; radius: number } {
  const height = style.size;
  const ratio = { full: 92, number: count > 9 ? 58 : 44, dot: 28 }[style.content];
  const radius = { pill: height / 2, rounded: height / 4, square: 0 }[style.shape];
  return {
    width: Math.floor((height * ratio) / 28),
    height,
    radius: Math.floor(radius),
  };
}
