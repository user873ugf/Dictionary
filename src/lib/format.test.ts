import { describe, expect, it } from "vitest";
import {
  formatMicros,
  formatMillis,
  modelDirName,
  pairLabel,
  formatShortcut,
  languageName,
  methodLabel,
  packFileName,
  posLabel,
  queryKindLabel,
} from "./format";

describe("formatShortcut", () => {
  it("usa Ctrl no Windows e no Linux", () => {
    expect(formatShortcut("CommandOrControl+Alt+T", "windows")).toBe("Ctrl+Alt+T");
    expect(formatShortcut("CommandOrControl+Alt+D", "linux")).toBe("Ctrl+Alt+D");
  });

  it("usa os símbolos do macOS", () => {
    expect(formatShortcut("CommandOrControl+Alt+T", "macos")).toBe("⌘+⌥+T");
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

describe("formatShortcut com teclas extras", () => {
  it("mostra Win no Windows e Super no Linux", () => {
    expect(formatShortcut("Super+Shift+D", "windows")).toBe("Win+Shift+D");
    expect(formatShortcut("Super+Shift+D", "linux")).toBe("Super+Shift+D");
    expect(formatShortcut("Control+T", "macos")).toBe("⌃+T");
  });
});

describe("methodLabel", () => {
  it("descreve o método de captura", () => {
    expect(methodLabel("ui_automation")).toBe("lido via UI Automation");
    expect(methodLabel("clipboard")).toBe("lido via Ctrl+C");
    expect(methodLabel(null)).toBe("");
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
