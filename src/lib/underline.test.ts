import { describe, expect, it } from "vitest";
import {
  cssText,
  defaultStyles,
  inlineMarkCss,
  markLayers,
  rgba,
  styleFor,
  waveImage,
} from "./underline";

const word = { left: 10, top: 20, width: 50, height: 16 };

describe("underline", () => {
  it("defaults match the Rust settings", () => {
    const s = defaultStyles();
    expect(s.spelling.color).toBe("#e53935");
    expect(s.grammar.color).toBe("#ef8f00");
    expect(s.style.line).toBe("straight");
    expect(Object.keys(s)).toHaveLength(7);
  });

  it("clamps bad values", () => {
    const s = styleFor(
      {
        spelling: {
          ...defaultStyles().spelling,
          color: "red",
          thickness: 99,
          line_opacity: -5,
        },
      },
      "spelling",
    );
    expect(s.color).toBe("#e53935");
    expect(s.thickness).toBe(6);
    expect(s.line_opacity).toBe(0);
    expect(styleFor(null, "grammar").color).toBe("#ef8f00");
  });

  it("converts colors", () => {
    expect(rgba("#e53935", 40)).toBe("rgba(229, 57, 53, 0.4)");
  });

  it("draws background and straight line", () => {
    const layers = markLayers(styleFor(null, "spelling"), word);
    expect(layers.map((l) => l.kind)).toEqual(["background", "line"]);
    expect(layers[1].top).toBe(33);
    expect(layers[1].height).toBe(3);
  });

  it("hides invisible types and no-line, no-background styles", () => {
    expect(
      markLayers({ ...styleFor(null, "style"), visible: false }, word),
    ).toEqual([]);
    expect(
      markLayers(
        { ...styleFor(null, "style"), line: "none", background: false },
        word,
      ),
    ).toEqual([]);
  });

  it("draws the other line styles", () => {
    const base = { ...styleFor(null, "grammar"), background: false };
    expect(
      markLayers({ ...base, line: "dotted" }, word)[0].css["border-bottom"],
    ).toContain("dotted");
    expect(markLayers({ ...base, line: "double" }, word)[0].height).toBe(9);
    const wave = markLayers({ ...base, line: "wavy" }, word)[0];
    expect(wave.css.background).toContain("data:image/svg+xml");
    expect(cssText(wave.css)).toMatch(/^background: url/);
  });

  it("builds a wave image sized by thickness", () => {
    const w = waveImage("#e53935", 100, 2);
    expect(w.width).toBe(8);
    expect(w.height).toBe(8);
    expect(decodeURIComponent(w.url)).toContain("stroke='#e53935'");
  });
});

describe("inlineMarkCss", () => {
  it("maps the line style to text-decoration", () => {
    const css = inlineMarkCss(styleFor(null, "spelling"));
    expect(css["text-decoration-style"]).toBe("solid");
    expect(css["text-decoration-thickness"]).toBe("3px");
    expect(css.background).toBe("rgba(229, 57, 53, 0.15)");
    expect(inlineMarkCss({ ...styleFor(null, "spelling"), line: "wavy" })["text-decoration-style"]).toBe("wavy");
    expect(inlineMarkCss({ ...styleFor(null, "spelling"), visible: false })).toEqual({});
  });
});
