// Aparência das marcas do corretor no PC inteiro. Espelha `UnderlineStyles`
// em `src-tauri/src/settings.rs`; a janela transparente (Overlay.svelte) e a
// prévia das Configurações desenham com as mesmas funções.
import type { Category } from "./grammar";

export type LineStyle =
  | "wavy"
  | "straight"
  | "dotted"
  | "dashed"
  | "double"
  | "none";

export interface MarkStyle {
  /** Mostrar este tipo de erro na tela. */
  visible: boolean;
  /** Cor em `#rrggbb`. */
  color: string;
  line: LineStyle;
  /** Espessura da linha em pixels (1 a 6). */
  thickness: number;
  /** Opacidade da linha, de 0 a 100. */
  line_opacity: number;
  /** Fundo colorido atrás da palavra. */
  background: boolean;
  /** Opacidade do fundo, de 0 a 100. */
  background_opacity: number;
}

export type UnderlineStyles = Record<Category, MarkStyle>;

export const LINE_STYLES: { id: LineStyle; label: string }[] = [
  { id: "straight", label: "Reta" },
  { id: "wavy", label: "Ondulada" },
  { id: "dotted", label: "Pontilhada" },
  { id: "dashed", label: "Tracejada" },
  { id: "double", label: "Dupla" },
  { id: "none", label: "Sem linha" },
];

const COLORS: Record<Category, string> = {
  spelling: "#e53935",
  grammar: "#ef8f00",
  punctuation: "#8e24aa",
  typography: "#00897b",
  confused_words: "#d81b60",
  style: "#1e88e5",
  other: "#757575",
};

export function defaultStyle(category: Category): MarkStyle {
  return {
    visible: true,
    color: COLORS[category] ?? COLORS.other,
    line: "straight",
    thickness: 3,
    line_opacity: 90,
    background: true,
    background_opacity: 15,
  };
}

export function defaultStyles(): UnderlineStyles {
  const out = {} as UnderlineStyles;
  for (const c of Object.keys(COLORS) as Category[]) out[c] = defaultStyle(c);
  return out;
}

/** Estilo de um tipo de erro, com valores fora da faixa corrigidos. */
export function styleFor(
  styles: Partial<UnderlineStyles> | null | undefined,
  category: Category,
): MarkStyle {
  const base = defaultStyle(category);
  const s = { ...base, ...(styles?.[category] ?? {}) };
  return {
    ...s,
    color: /^#[0-9a-fA-F]{6}$/.test(s.color) ? s.color : base.color,
    thickness: clamp(Math.round(s.thickness), 1, 6),
    line_opacity: clamp(Math.round(s.line_opacity), 0, 100),
    background_opacity: clamp(Math.round(s.background_opacity), 0, 100),
  };
}

function clamp(n: number, lo: number, hi: number): number {
  return Number.isFinite(n) ? Math.min(hi, Math.max(lo, n)) : lo;
}

/** `#e53935` + 40 → `rgba(229, 57, 53, 0.4)`. */
export function rgba(hex: string, opacity: number): string {
  const n = parseInt(hex.slice(1), 16);
  const a = clamp(opacity, 0, 100) / 100;
  return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${a})`;
}

/** Onda em SVG, repetida na horizontal. */
export function waveImage(
  color: string,
  opacity: number,
  thickness: number,
): { url: string; width: number; height: number } {
  const amp = thickness + 1;
  const height = 2 * amp + thickness;
  const width = Math.max(4, thickness * 4);
  const mid = height / 2;
  const svg =
    `<svg xmlns='http://www.w3.org/2000/svg' width='${width}' height='${height}'>` +
    `<path d='M0 ${mid} Q ${width / 4} ${mid - amp} ${width / 2} ${mid} T ${width} ${mid}' ` +
    `fill='none' stroke='${color}' stroke-opacity='${clamp(opacity, 0, 100) / 100}' stroke-width='${thickness}'/></svg>`;
  return {
    url: `url("data:image/svg+xml,${encodeURIComponent(svg)}")`,
    width,
    height,
  };
}

export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Uma camada a desenhar: posição em pixels CSS e o estilo dela. */
export interface Layer extends Box {
  kind: "background" | "line";
  css: Record<string, string>;
}

/**
 * Camadas de uma palavra marcada: o fundo (se houver) e a linha embaixo.
 * `word` já em pixels CSS.
 */
export function markLayers(style: MarkStyle, word: Box): Layer[] {
  if (!style.visible || word.width <= 0) return [];
  const layers: Layer[] = [];
  if (style.background && style.background_opacity > 0) {
    layers.push({
      kind: "background",
      ...word,
      css: {
        background: rgba(style.color, style.background_opacity),
        "border-radius": "2px",
      },
    });
  }
  const t = style.thickness;
  const color = rgba(style.color, style.line_opacity);
  const bottom = word.top + word.height;
  switch (style.line) {
    case "none":
      break;
    case "straight":
      layers.push({
        kind: "line",
        left: word.left,
        top: bottom - t,
        width: word.width,
        height: t,
        css: { background: color },
      });
      break;
    case "dotted":
    case "dashed":
      layers.push({
        kind: "line",
        left: word.left,
        top: bottom - t,
        width: word.width,
        height: t,
        css: { "border-bottom": `${t}px ${style.line} ${color}` },
      });
      break;
    case "double": {
      const h = Math.max(3, t * 3);
      layers.push({
        kind: "line",
        left: word.left,
        top: bottom - h,
        width: word.width,
        height: h,
        css: { "border-bottom": `${h}px double ${color}` },
      });
      break;
    }
    case "wavy": {
      const w = waveImage(style.color, style.line_opacity, t);
      layers.push({
        kind: "line",
        left: word.left,
        top: bottom - w.height + 1,
        width: word.width,
        height: w.height,
        css: {
          background: `${w.url} 0 0 / ${w.width}px ${w.height}px repeat-x`,
        },
      });
      break;
    }
  }
  return layers;
}

/** `{a: "1", b: "2"}` → `a: 1; b: 2`, para o atributo `style`. */
export function cssText(css: Record<string, string>): string {
  return Object.entries(css)
    .map(([k, v]) => `${k}: ${v}`)
    .join("; ");
}

/**
 * Estilo de um erro dentro de um texto (a caixa da aba Corrigir), com
 * `text-decoration` em vez de camadas: a linha acompanha a quebra de linha.
 */
export function inlineMarkCss(style: MarkStyle): Record<string, string> {
  if (!style.visible) return {};
  const css: Record<string, string> = {};
  if (style.background && style.background_opacity > 0) {
    css.background = rgba(style.color, style.background_opacity);
    css["border-radius"] = "2px";
  }
  if (style.line !== "none") {
    css["text-decoration-line"] = "underline";
    css["text-decoration-style"] = style.line === "straight" ? "solid" : style.line;
    css["text-decoration-color"] = rgba(style.color, style.line_opacity);
    css["text-decoration-thickness"] = `${style.thickness}px`;
    css["text-decoration-skip-ink"] = "none";
    css["text-underline-offset"] = "3px";
  }
  return css;
}
