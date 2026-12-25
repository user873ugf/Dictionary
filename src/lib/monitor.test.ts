import { describe, expect, it } from "vitest";
import {
  countLanguages,
  describeStatus,
  parseAppList,
  type MonitorStatus,
} from "./monitor";

describe("corretor global", () => {
  it("lê a lista de apps sem repetir", () => {
    expect(
      parseAppList(" KeePass.exe\nbanco, keepass ;\n\nobsidian "),
    ).toEqual(["KeePass.exe", "banco", "obsidian"]);
  });

  it("descreve o estado", () => {
    const base = { enabled: true, paused: false, marks: { state: "ready" as const } };
    const skipped: MonitorStatus = {
      ...base,
      state: "skipped",
      app: "keepassxc",
      reason: "excluded_app",
      message: "app na lista de excluídos",
    };
    expect(describeStatus(skipped)).toBe(
      "keepassxc: app na lista de excluídos.",
    );
    const watching = {
      ...base,
      state: "watching" as const,
      app: "gnome-text-editor",
      control: "entry",
      marked: 1,
      positions: true,
    };
    expect(describeStatus({ ...watching, errors: 0 })).toContain("gnome-text-editor");
    expect(describeStatus({ ...watching, errors: 1 })).toContain("1 erro, 1 marcado na tela.");
    expect(describeStatus({ ...watching, errors: 2, marked: 2 })).toContain(
      "2 erros, 2 marcados na tela.",
    );
    expect(describeStatus({ ...watching, errors: 2, positions: false })).toContain("só com o selo");
    expect(
      describeStatus({ ...watching, errors: 2, marks: { state: "building" } }),
    ).toContain("2 erros.");
  });

  it("conta as frases por idioma", () => {
    const counts = countLanguages(["pt-BR", null, "pt-BR", "en-US"]);
    expect(counts.get("pt-BR")).toBe(2);
    expect(counts.get(null)).toBe(1);
  });
});
