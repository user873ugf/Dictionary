import { describe, expect, it } from "vitest";
import {
  applyAll,
  applyReplacement,
  categoryInfo,
  countByCategory,
  segments,
  withoutIssue,
  type Category,
  type GrammarIssue,
} from "./grammar";

function issue(offset: number, length: number, category: Category, replacements: string[] = []): GrammarIssue {
  return {
    offset,
    length,
    error: "",
    message: "",
    short_message: null,
    replacements,
    category,
    category_name: "",
    rule_id: "R",
    rule: "",
    issue_type: "",
    sentence: "",
    urls: [],
  };
}

const TEXT = "Eu fui no mercado , mais não comprei umm pão.";
// "no" (7,2) gramática; " ," (17,2) tipografia; "mais" (20,4) confusão; "umm" (37,3) ortografia.
const ISSUES = [
  issue(7, 2, "grammar", ["ao"]),
  issue(17, 2, "typography", [","]),
  issue(20, 4, "confused_words", ["mas"]),
  issue(37, 3, "spelling", ["um", "uma"]),
];

describe("segments", () => {
  it("alterna trechos normais e marcados", () => {
    const parts = segments(TEXT, ISSUES);
    expect(parts.map((p) => p.text).join("")).toBe(TEXT);
    const marked = parts.filter((p) => p.issue !== null).map((p) => p.text);
    expect(marked).toEqual(["no", " ,", "mais", "umm"]);
  });

  it("respeita os filtros e ignora sobreposições", () => {
    const parts = segments(TEXT, [...ISSUES, issue(20, 8, "style")], (i) => i.category !== "spelling");
    const marked = parts.filter((p) => p.issue !== null).map((p) => p.text);
    // No mesmo ponto, o trecho maior vence.
    expect(marked).toEqual(["no", " ,", "mais não"]);
  });

  it("conta emoji como o LanguageTool (UTF-16)", () => {
    const text = "😀 He go";
    const parts = segments(text, [issue(6, 2, "grammar")]);
    expect(parts.find((p) => p.issue === 0)?.text).toBe("go");
  });
});

describe("applyReplacement", () => {
  it("troca o trecho e desloca os erros seguintes", () => {
    const r = applyReplacement(TEXT, ISSUES, 1, ",");
    expect(r.text).toBe("Eu fui no mercado, mais não comprei umm pão.");
    expect(r.issues).toHaveLength(3);
    const parts = segments(r.text, r.issues).filter((p) => p.issue !== null);
    expect(parts.map((p) => p.text)).toEqual(["no", "mais", "umm"]);
  });

  it("tira erros sobrepostos ao aplicado", () => {
    const r = applyReplacement("vão a escola", [issue(0, 5, "grammar", ["vão à"]), issue(4, 1, "other")], 0, "vão à");
    expect(r.text).toBe("vão à escola");
    expect(r.issues).toEqual([]);
  });
});

describe("applyAll", () => {
  it("aplica a primeira sugestão de cada erro visível", () => {
    const r = applyAll(TEXT, ISSUES, (i) => i.category !== "grammar");
    expect(r.text).toBe("Eu fui no mercado, mas não comprei um pão.");
    expect(r.applied.map((a) => a.replacement)).toEqual(["um", "mas", ","]);
    expect(r.issues.map((i) => i.category)).toEqual(["grammar"]);
  });
});

describe("helpers", () => {
  it("conta por categoria e tira um erro", () => {
    const counts = countByCategory([...ISSUES, issue(0, 1, "spelling")]);
    expect(counts.get("spelling")).toBe(2);
    expect(counts.get("style")).toBeUndefined();
    expect(withoutIssue(ISSUES, 0)).toHaveLength(3);
    expect(categoryInfo("punctuation").label).toBe("Pontuação");
  });
});
