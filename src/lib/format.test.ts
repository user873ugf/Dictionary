import { describe, expect, it } from "vitest";
import {
  formatMicros,
  formatMillis,
  modelDirName,
  pairLabel,
  formatShortcut,
  languageName,
  packFileName,
  posLabel,
  queryKindLabel,
} from "./format";

describe("formatShortcut", () => {
  it("mostra os nomes das teclas do Linux", () => {
    expect(formatShortcut("CommandOrControl+Alt+T")).toBe("Ctrl+Alt+T");
    expect(formatShortcut("Super+Shift+D")).toBe("Super+Shift+D");
    expect(formatShortcut("Control+T")).toBe("Ctrl+T");
  });
});

describe("packFileName", () => {
  it("segue o padrão dos pacotes do Rust", () => {
    expect(packFileName({ source: "pt", target: "pt" })).toBe("pt.sqlite");
    expect(packFileName({ source: "en", target: "pt" })).toBe("en-pt.sqlite");
  });
});

describe("queryKindLabel", () => {
  it("descreve cada tipo de consulta", () => {
    expect(queryKindLabel("lookup")).toBe("Consultar no dicionário");
    expect(queryKindLabel("sentence")).toBe("Traduzir como frase");
  });
});

describe("dicionário", () => {
  it("traduz classes gramaticais e idiomas", () => {
    expect(posLabel("verb")).toBe("verbo");
    expect(posLabel("verb", "Forma verbal", "pt")).toBe("forma verbal");
    expect(posLabel("verb", "Verb", "en")).toBe("verbo");
    expect(posLabel("xyz")).toBe("xyz");
    expect(languageName("en")).toBe("Inglês");
  });

  it("formata o tempo da busca", () => {
    expect(formatMicros(1234)).toBe("1,2 ms");
    expect(formatMicros(48_600)).toBe("49 ms");
  });
});

describe("tradutor", () => {
  it("formata o tempo da tradução", () => {
    expect(formatMillis(850.4)).toBe("850 ms");
    expect(formatMillis(1234)).toBe("1,2 s");
  });

  it("nomeia o par e a pasta do modelo", () => {
    expect(pairLabel("en", "pt")).toBe("Inglês → Português");
    expect(modelDirName("pt", "en")).toBe("opus-mt-pt-en");
  });
});
