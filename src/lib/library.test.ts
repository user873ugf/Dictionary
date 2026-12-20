import { describe, expect, it } from "vitest";
import {
  dayLabel,
  errorCategoryLabel,
  groupByDay,
  historyKindLabel,
  libraryKey,
  originLabel,
  percent,
  periodStart,
  recentSearches,
  sentenceWords,
  timeLabel,
} from "./format";

// 19/12/2026 (sábado), 15:30 no fuso local.
const NOW = new Date(2026, 11, 19, 15, 30).getTime();
const at = (d: number, h = 10, m = 0, month = 11, year = 2026) =>
  new Date(year, month, d, h, m).getTime();

describe("libraryKey", () => {
  it("ignora caixa e espaços extras, como o Rust", () => {
    expect(libraryKey("  By \n and   Large ")).toBe("by and large");
    expect(libraryKey("Ação")).toBe("ação");
  });
});

describe("dayLabel", () => {
  it("usa hoje, ontem, o dia da semana e a data", () => {
    expect(dayLabel(at(19, 0, 1), NOW)).toBe("Hoje");
    expect(dayLabel(at(18, 23, 59), NOW)).toBe("Ontem");
    expect(dayLabel(at(15), NOW)).toBe("terça-feira");
    expect(dayLabel(at(2), NOW)).toBe("2 de dezembro");
    expect(dayLabel(at(2, 10, 0, 11, 2025), NOW)).toBe("02/12/2025");
  });
});

describe("timeLabel", () => {
  it("mostra hora e minuto com dois dígitos", () => {
    expect(timeLabel(at(19, 9, 5))).toBe("09:05");
  });
});

describe("groupByDay", () => {
  it("junta itens seguidos do mesmo dia", () => {
    const items = [at(19, 14), at(19, 9), at(18), at(15)];
    const groups = groupByDay(items, (x) => x, NOW);
    expect(groups.map((g) => [g.day, g.items.length])).toEqual([
      ["Hoje", 2],
      ["Ontem", 1],
      ["terça-feira", 1],
    ]);
  });
});

describe("sentenceWords", () => {
  it("separa as palavras sem pontuação, números nem repetição", () => {
    expect(sentenceWords("I went home, home. 42 times!")).toEqual(["I", "went", "home", "times"]);
  });
  it("mantém apóstrofos, hífens e acentos", () => {
    expect(sentenceWords("Don’t forget the guarda-chuva, você.")).toEqual([
      "Don't",
      "forget",
      "the",
      "guarda-chuva",
      "você",
    ]);
  });
  it("devolve vazio sem letras", () => {
    expect(sentenceWords("123 ...")).toEqual([]);
  });
});

describe("recentSearches", () => {
  it("tira correções e repetições entre tipos", () => {
    const list = [
      { text: "Go", kind: "translation" },
      { text: "concerteza", kind: "correction" },
      { text: "go", kind: "lookup" },
      { text: "fazer", kind: "lookup" },
      { text: "casa", kind: "lookup" },
    ];
    expect(recentSearches(list, 2).map((h) => h.text)).toEqual(["Go", "fazer"]);
  });
});

describe("rótulos e períodos", () => {
  it("traduz tipos, origens e categorias", () => {
    expect(historyKindLabel("lookup")).toBe("Dicionário");
    expect(originLabel("translate_tab")).toBe("Traduzir");
    expect(originLabel("global")).toBe("PC inteiro");
    expect(errorCategoryLabel("confused_words")).toBe("Palavras confundidas");
    expect(errorCategoryLabel(null)).toBe("Outros");
  });

  it("calcula porcentagens e o início do período", () => {
    expect(percent(1, 3)).toBe("33%");
    expect(percent(1, 0)).toBe("0%");
    expect(periodStart(null, NOW)).toBeNull();
    expect(periodStart(1, NOW)).toBe(new Date(2026, 11, 19).getTime());
    expect(periodStart(7, NOW)).toBe(new Date(2026, 11, 13).getTime());
  });
});
