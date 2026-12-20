import { describe, expect, it } from "vitest";
import type { Card } from "./api";
import { defaultFileName, fileName, pickCards, sourceLabel, summary } from "./flashcards";

const card = (front: string): Card => ({
  front,
  back: "x",
  example: null,
  pos: null,
  lang: null,
  source: "lookups",
  count: 1,
  tags: [],
});

describe("flashcards", () => {
  it("nomeia o arquivo pela data", () => {
    expect(defaultFileName(new Date(2026, 11, 9))).toBe("Flashcards 09-12-2026");
  });

  it("tira os cartões desmarcados", () => {
    const cards = [card("a"), card("b"), card("c")];
    expect(pickCards(cards, new Set([1])).map((c) => c.front)).toEqual(["a", "c"]);
  });

  it("resume com os itens de fora", () => {
    expect(summary(1, 0)).toBe("1 cartão");
    expect(summary(12, 3)).toBe("12 cartões (3 itens sem verso ficaram de fora)");
    expect(summary(2, 1)).toBe("2 cartões (1 item sem verso ficou de fora)");
  });

  it("rótulos e nomes de arquivo", () => {
    expect(sourceLabel("errors")).toBe("Erros do corretor");
    expect(sourceLabel("manual")).toBe("Manual");
    expect(fileName("C:\\Users\\a\\Downloads\\x (2).csv")).toBe("x (2).csv");
    expect(fileName("/home/a/x.csv")).toBe("x.csv");
  });
});
