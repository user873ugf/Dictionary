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
      parseAppList(" KeePass.exe\nbanco, keepass ;\n\nWhatsApp.exe "),
    ).toEqual(["KeePass.exe", "banco", "WhatsApp.exe"]);
  });

  it("descreve o estado", () => {
    const base = { enabled: true, paused: false, supported: true };
    const skipped: MonitorStatus = {
      ...base,
      state: "skipped",
      app: "KeePass.exe",
      reason: "excluded_app",
      message: "app na lista de excluídos",
    };
    expect(describeStatus(skipped)).toBe(
      "KeePass.exe: app na lista de excluídos.",
    );
    const watching = {
      ...base,
      state: "watching" as const,
      app: "notepad.exe",
      control: "Edit",
    };
    expect(
      describeStatus({ ...watching, errors: 0, marked: 0, positions: true }),
    ).toContain("notepad.exe");
    expect(
      describeStatus({ ...watching, errors: 2, marked: 2, positions: true }),
    ).toContain("2 erros, 2 sublinhados");
    expect(
      describeStatus({ ...watching, errors: 1, marked: 0, positions: false }),
    ).toContain("não informa a posição");
  });

  it("conta as frases por idioma", () => {
    const counts = countLanguages(["pt-BR", null, "pt-BR", "en-US"]);
    expect(counts.get("pt-BR")).toBe(2);
    expect(counts.get(null)).toBe(1);
  });
});
