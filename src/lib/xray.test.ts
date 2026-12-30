import { describe, expect, it } from "vitest";
import {
  batches,
  CLASSES,
  countKinds,
  FUNCTIONS,
  kindInfo,
  kindOf,
  partOf,
  termText,
  xraySegments,
  type XraySentence,
  type XrayWord,
} from "./xray";

function word(form: string, offset: number, length: number, extra: Partial<XrayWord>): XrayWord {
  return {
    form,
    lemma: form,
    offset,
    length,
    class: "noun",
    class_name: "",
    function: "subject",
    function_name: "",
    details: [],
    notes: [],
    class_doubt: false,
    function_doubt: null,
    class_corrected: false,
    function_corrected: false,
    head: null,
    term: null,
    ...extra,
  };
}

const TEXT = "Ela gosta da escola.";
const SENTENCE: XraySentence = {
  words: [
    word("Ela", 0, 3, { class: "pronoun", term: 0 }),
    word("gosta", 4, 5, { class: "verb", function: "verb", term: 1 }),
    word("de", 10, 2, { class: "preposition", function: "connective", term: 2 }),
    word("a", 10, 2, { class: "article", function: "adnominal_adjunct", term: 2 }),
    word("escola", 13, 6, { function: "indirect_object", term: 2 }),
    word(".", 19, 1, { class: "punctuation", function: "punctuation" }),
  ],
  terms: [
    { function: "subject", name: "Sujeito", words: [0], core: 0 },
    { function: "verb", name: "Verbo", words: [1], core: 1 },
    { function: "indirect_object", name: "Objeto indireto", words: [2, 3, 4], core: 4 },
  ],
};

describe("xraySegments", () => {
  it("covers the whole sentence and joins the parts of a contraction", () => {
    const segments = xraySegments(TEXT, SENTENCE);
    expect(segments.map((s) => s.text).join("")).toBe(TEXT);
    expect(segments.find((s) => s.text === "da")?.words).toEqual([2, 3]);
    expect(segments.find((s) => s.text === "escola")?.words).toEqual([4]);
  });

  it("keeps the text of a sentence without words", () => {
    expect(xraySegments("…", { words: [], terms: [] })).toEqual([{ start: 0, text: "…", words: [] }]);
  });
});

describe("kindOf", () => {
  it("uses the class, the term or the word itself", () => {
    expect(kindOf(SENTENCE, 3, "class", true)).toBe("article");
    expect(kindOf(SENTENCE, 3, "function", true)).toBe("indirect_object");
    expect(kindOf(SENTENCE, 3, "function", false)).toBe("adnominal_adjunct");
    expect(kindOf(SENTENCE, 5, "class", true)).toBeNull();
  });
});

it("counts terms once and words one by one", () => {
  expect(countKinds([SENTENCE], "function", true).get("indirect_object")).toBe(1);
  expect(countKinds([SENTENCE], "function", false).get("connective")).toBe(1);
  expect(countKinds([SENTENCE], "class", true).get("punctuation")).toBeUndefined();
});

it("writes a term as it is in the sentence", () => {
  expect(termText(TEXT, SENTENCE, SENTENCE.terms[2])).toBe("da escola");
  expect(termText(TEXT, SENTENCE, { ...SENTENCE.terms[2], words: [3, 4] })).toBe("a escola");
});

it("tells the parts of a contraction apart", () => {
  expect([2, 3, 4].map((i) => partOf(SENTENCE, i))).toEqual([0, 1, 0]);
});

it("batches neighbours of the same language", () => {
  const pieces = (["pt", "pt", "pt", "en", "pt"] as const).map((language, offset) => ({
    offset,
    length: 1,
    language,
  }));
  expect(batches(pieces, 2)).toEqual([[0, 1], [2], [3], [4]]);
  expect(batches([], 2)).toEqual([]);
});

it("gives each kind its own color", () => {
  for (const list of [CLASSES, FUNCTIONS]) {
    expect(new Set(list.map((k) => k.color)).size).toBe(list.length);
  }
  expect(kindInfo("class", "verb").label).toBe("Verbo");
  expect(kindInfo("function", "???").label).toBe("Outra");
});
