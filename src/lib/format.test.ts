import { describe, expect, it } from "vitest";
import { formatShortcut, methodLabel, packFileName, queryKindLabel } from "./format";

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
