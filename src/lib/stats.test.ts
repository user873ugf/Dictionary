import { describe, expect, it } from "vitest";
import { categoryKey, trendBuckets } from "./stats";

const DAY = 86_400_000;

describe("categoryKey", () => {
  it("leva categorias desconhecidas para other", () => {
    expect(categoryKey("grammar")).toBe("grammar");
    expect(categoryKey("TYPOS")).toBe("other");
    expect(categoryKey(null)).toBe("other");
  });
});

describe("trendBuckets", () => {
  it("preenche os dias vazios e soma por categoria na ordem fixa", () => {
    const off = -180; // UTC-3
    const midnight = (d: number) => d * DAY + 3 * 3_600_000;
    const points = [
      { start: midnight(10), category: "style", count: 1 },
      { start: midnight(10), category: "spelling", count: 2 },
      { start: midnight(12), category: "XYZ", count: 1 },
    ];
    const b = trendBuckets(points, midnight(10) + 5, midnight(13) + 1000, off, 1);
    expect(b.map((x) => x.total)).toEqual([3, 0, 1, 0]);
    expect(b[0].start).toBe(midnight(10));
    expect(b[0].parts.map((p) => p.category)).toEqual(["spelling", "style"]);
    expect(b[2].parts).toEqual([{ category: "other", count: 1 }]);
  });
});
