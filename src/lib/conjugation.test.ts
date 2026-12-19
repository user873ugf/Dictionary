import { describe, expect, it } from "vitest";
import type { Conjugation } from "./api";
import { conjugationView, englishParts } from "./conjugation";

const f = (form: string, ...tags: string[]) => ({ form, tags });

const fazer: Conjugation = {
  language: "pt",
  lemma: "fazer",
  complete: true,
  forms: [
    f("fazendo", "gerund"),
    f("feito", "participle"),
    f("faço", "singular", "first-person", "indicative", "present"),
    f("fazes", "singular", "second-person", "indicative", "present"),
    f("faz", "singular", "third-person", "indicative", "present"),
    f("fazemos", "plural", "first-person", "indicative", "present"),
    f("fazeis", "plural", "second-person", "indicative", "present"),
    f("fazem", "plural", "third-person", "indicative", "present"),
    f("fiz", "singular", "first-person", "indicative", "past"),
    f("fazia", "singular", "first-person", "indicative", "past", "continuative"),
    f("fizera", "singular", "first-person", "indicative", "pluperfect"),
    f("farei", "singular", "first-person", "indicative", "future", "present"),
    f("faria", "singular", "first-person", "indicative", "future", "past"),
    // A mesma forma em duas pessoas (1.ª e 3.ª do subjuntivo).
    f("faça", "singular", "first-person", "subjunctive", "conjunctive", "present"),
    f("faça", "singular", "third-person", "subjunctive", "conjunctive", "present"),
    f("fizesse", "singular", "first-person", "subjunctive", "conjunctive", "past", "continuative"),
    f("fizer", "singular", "first-person", "subjunctive", "conjunctive", "future"),
    f("faze", "singular", "second-person", "imperative", "affirmative"),
    f("faz", "singular", "second-person", "imperative", "affirmative"),
    f("não faças", "singular", "second-person", "imperative", "negative"),
    f("fazer", "singular", "first-person", "personal", "infinitive"),
    f("fazermos", "plural", "first-person", "personal", "infinitive"),
  ],
};

describe("conjugationView (português)", () => {
  const view = conjugationView(fazer)!;
  const tense = (mood: string, title: string) =>
    view.moods.find((m) => m.title === mood)!.tenses.find((t) => t.title === title)!;

  it("mostra as formas nominais", () => {
    expect(view.summary).toEqual([
      { label: "Infinitivo", value: "fazer" },
      { label: "Gerúndio", value: "fazendo" },
      { label: "Particípio", value: "feito" },
    ]);
  });

  it("separa os tempos do indicativo pelas tags", () => {
    expect(tense("Indicativo", "Presente").rows.map((r) => r.form)).toEqual([
      "faço",
      "fazes",
      "faz",
      "fazemos",
      "fazeis",
      "fazem",
    ]);
    expect(tense("Indicativo", "Pretérito perfeito").rows[0].form).toBe("fiz");
    expect(tense("Indicativo", "Pretérito imperfeito").rows[0].form).toBe("fazia");
    expect(tense("Indicativo", "Pretérito mais-que-perfeito").rows[0].form).toBe("fizera");
    expect(tense("Indicativo", "Futuro do presente").rows[0].form).toBe("farei");
    expect(tense("Indicativo", "Futuro do pretérito").rows[0].form).toBe("faria");
  });

  it("repete a forma que ocupa duas pessoas", () => {
    const rows = tense("Subjuntivo", "Presente").rows;
    expect(rows[0]).toEqual({ person: "eu", form: "faça" });
    expect(rows[2]).toEqual({ person: "ele/ela", form: "faça" });
    expect(tense("Subjuntivo", "Pretérito imperfeito").rows[0].form).toBe("fizesse");
    expect(tense("Subjuntivo", "Futuro").rows[0].form).toBe("fizer");
  });

  it("junta grafias e deixa no imperativo só quem tem forma", () => {
    const afirmativo = tense("Imperativo", "Afirmativo").rows;
    expect(afirmativo).toEqual([{ person: "tu", form: "faze / faz" }]);
    expect(tense("Imperativo", "Negativo").rows[0].form).toBe("não faças");
  });

  it("inclui o infinitivo pessoal, mesmo igual ao infinitivo", () => {
    const mood = view.moods.find((m) => m.tenses[0].title === "Infinitivo pessoal")!;
    expect(mood.title).toBe("");
    expect(mood.tenses[0].rows[0].form).toBe("fazer");
    expect(mood.tenses[0].rows[3].form).toBe("fazermos");
  });

  it("marca o pacote antigo como incompleto", () => {
    expect(view.incomplete).toBe(false);
    expect(conjugationView({ ...fazer, complete: false })!.incomplete).toBe(true);
  });
});

const go: Conjugation = {
  language: "en",
  lemma: "go",
  complete: true,
  forms: [
    f("goes", "present", "singular", "third-person"),
    f("going", "participle", "present"),
    f("went", "past"),
    f("gone", "participle", "past"),
    f("goest", "archaic", "present", "second-person", "singular"),
  ],
};

describe("conjugationView (inglês)", () => {
  const view = conjugationView(go)!;
  const tense = (title: string) =>
    view.moods.flatMap((m) => m.tenses).find((t) => t.title === title)!;

  it("acha as formas simples e ignora as arcaicas", () => {
    expect(englishParts(go)).toEqual({
      base: "go",
      third: "goes",
      past: "went",
      presentParticiple: "going",
      pastParticiple: "gone",
    });
  });

  it("monta os tempos com os auxiliares", () => {
    expect(tense("Presente").rows.map((r) => r.form)).toEqual(["go", "go", "goes", "go", "go", "go"]);
    expect(tense("Passado").rows[0]).toEqual({ person: "I", form: "went" });
    expect(tense("Futuro").rows[0].form).toBe("will go");
    expect(tense("Presente contínuo").rows.slice(0, 3).map((r) => r.form)).toEqual([
      "am going",
      "are going",
      "is going",
    ]);
    expect(tense("Passado contínuo").rows[1].form).toBe("were going");
    expect(tense("Presente perfeito").rows[2].form).toBe("has gone");
    expect(tense("Passado perfeito").rows[0].form).toBe("had gone");
    expect(tense("Imperativo").rows[1].form).toBe("let's go");
    expect(view.incomplete).toBe(false);
  });

  it("conjuga o verbo to be à parte", () => {
    const be = conjugationView({
      language: "en",
      lemma: "be",
      complete: true,
      forms: [f("being", "participle", "present"), f("been", "participle", "past")],
    })!;
    const t = (title: string) => be.moods.flatMap((m) => m.tenses).find((x) => x.title === title)!;
    expect(t("Presente").rows.map((r) => r.form)).toEqual(["am", "are", "is", "are", "are", "are"]);
    expect(t("Passado").rows.map((r) => r.form)).toEqual(["was", "were", "was", "were", "were", "were"]);
    expect(t("Imperativo").rows[2].form).toBe("don't be");
  });

  it("sem o passado (pacote antigo), pula o tempo e avisa", () => {
    const put = conjugationView({
      language: "en",
      lemma: "put",
      complete: false,
      forms: [f("puts", "present", "singular", "third-person"), f("putting", "participle", "present")],
    })!;
    const titles = put.moods.flatMap((m) => m.tenses).map((t) => t.title);
    expect(titles).not.toContain("Passado");
    expect(titles).toContain("Presente contínuo");
    expect(put.incomplete).toBe(true);
  });

  it("sem formas, não mostra nada", () => {
    expect(conjugationView(null)).toBeNull();
    expect(conjugationView({ ...go, forms: [] })).toBeNull();
  });
});
