import { describe, expect, it } from "vitest";
import { historyKind, ShownRecorder } from "./history";

describe("historyKind", () => {
  it("conta frases como tradução e palavras pela aba", () => {
    expect(historyKind("sentence", "dictionary")).toBe("translation");
    expect(historyKind("lookup", "translation")).toBe("translation");
    expect(historyKind("lookup", "dictionary")).toBe("lookup");
  });
});

describe("ShownRecorder", () => {
  function recorder() {
    const calls: string[] = [];
    const r = new ShownRecorder("popup", async (text, origin, kind) => {
      calls.push(`${origin}:${kind}:${text}`);
      return null;
    });
    return { r, calls };
  }

  it("grava uma vez por aba e não repete ao trocar de volta", () => {
    const { r, calls } = recorder();
    r.record("went", "lookup", "translation");
    r.record("went", "lookup", "dictionary");
    r.record("went", "lookup", "translation");
    expect(calls).toEqual(["popup:translation:went", "popup:lookup:went"]);
  });

  it("não conta de novo ao voltar, mas conta numa nova consulta", () => {
    const { r, calls } = recorder();
    r.record("go", "lookup", "dictionary");
    r.record("went", "lookup", "dictionary");
    r.mark("go", "lookup", "dictionary");
    r.record("go", "lookup", "dictionary");
    expect(calls).toHaveLength(2);
    r.reset();
    r.record("go", "lookup", "dictionary");
    expect(calls).toHaveLength(3);
  });
});
