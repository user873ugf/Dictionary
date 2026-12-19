import { describe, expect, it } from "vitest";
import type { BilingualEntry } from "./api";
import { pickExamples, tagLabels } from "./bilingual";

const ex = (text: string, translation: string) => ({ text, translation, source: "Tatoeba" });

const anything: BilingualEntry = {
  id: 1,
  word: "anything",
  pos: "pron",
  pos_title: null,
  match: "exact",
  freq: 7,
  translations: [
    {
      word: "nada",
      sense: null,
      tags: [],
      freq: 5,
      examples: [
        ex("I didn't hear anything.", "Não ouvi nada."),
        ex("I don't know anything.", "Não sei nada."),
      ],
    },
    {
      word: "qualquer coisa",
      sense: "any thing of any kind",
      tags: ["feminine"],
      freq: 1,
      examples: [ex("Anything can happen.", "Qualquer coisa pode acontecer.")],
    },
    { word: "algo", sense: null, tags: [], freq: 0, examples: [] },
  ],
};

describe("pickExamples", () => {
  it("pega um exemplo por tradução, a mais frequente primeiro", () => {
    expect(pickExamples(anything, 2).map((x) => x.word)).toEqual(["nada", "qualquer coisa"]);
  });

  it("completa com o segundo exemplo quando sobra espaço", () => {
    expect(pickExamples(anything, 5).map((x) => x.translation)).toEqual([
      "Não ouvi nada.",
      "Qualquer coisa pode acontecer.",
      "Não sei nada.",
    ]);
  });

  it("não quebra sem exemplos", () => {
    expect(pickExamples({ ...anything, translations: [] }, 3)).toEqual([]);
  });
});

describe("tagLabels", () => {
  it("abrevia gênero e variante, sem repetir e ignorando o resto", () => {
    expect(tagLabels(["feminine", "Brazil", "feminine", "error-unknown-tag"])).toEqual([
      "f",
      "BR",
    ]);
  });
});
