import { describe, expect, it } from "vitest";
import { badgeBox, badgeColors, badgeLabel, defaultBadge } from "./badge";

describe("badge", () => {
  // Os mesmos valores do teste em `src-tauri/src/marks.rs`.
  it("uses the colors that the plugin draws", () => {
    expect(badgeColors(defaultBadge(), "#e53935")).toEqual({
      dot: "#e53935",
      background: "#fbe3e3",
      border: "#ec6c69",
      text: "#212121",
    });
  });

  it("picks a readable text color on a solid background", () => {
    const solid = { ...defaultBadge(), fill: "solid" as const, auto_color: false, border: false };
    const yellow = badgeColors({ ...solid, color: "#ffeb3b" }, "#e53935");
    expect(yellow).toEqual({
      dot: "#212121",
      background: "#ffeb3b",
      border: "#ffeb3b",
      text: "#212121",
    });
    expect(badgeColors({ ...solid, color: "#1e88e5" }, "#e53935").text).toBe("#ffffff");
  });

  it("writes the count as chosen", () => {
    const full = defaultBadge();
    expect(badgeLabel(full, 1)).toBe("1 erro");
    expect(badgeLabel(full, 120)).toBe("99+ erros");
    expect(badgeLabel({ ...full, content: "number" }, 3)).toBe("3");
    expect(badgeLabel({ ...full, content: "dot" }, 3)).toBe("");
  });

  it("keeps the proportions at any size", () => {
    const full = defaultBadge();
    expect(badgeBox(full, 3)).toEqual({ width: 92, height: 28, radius: 14 });
    expect(badgeBox({ ...full, size: 20, content: "dot", shape: "square" }, 3)).toEqual({
      width: 20,
      height: 20,
      radius: 0,
    });
  });
});
