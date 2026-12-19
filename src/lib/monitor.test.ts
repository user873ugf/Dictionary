import { describe, expect, it } from "vitest";
import { countLanguages, describeStatus, parseAppList, type MonitorStatus } from "./monitor";

describe("corretor global", () => {
  it("lê a lista de apps sem repetir", () => {
    expect(parseAppList(" KeePass.exe\nbanco, keepass ;\n\nWhatsApp.exe ")).toEqual([
      "KeePass.exe",
      "banco",
      "WhatsApp.exe",
    ]);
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
    expect(describeStatus(skipped)).toBe("KeePass.exe: app na lista de excluídos.");
    expect(describeStatus({ ...base, state: "watching", app: "notepad.exe", control: "Edit" })).toContain(
      "notepad.exe",
    );
  });

  it("conta as frases por idioma", () => {
    const counts = countLanguages(["pt-BR", null, "pt-BR", "en-US"]);
    expect(counts.get("pt-BR")).toBe(2);
    expect(counts.get(null)).toBe(1);
  });
});
