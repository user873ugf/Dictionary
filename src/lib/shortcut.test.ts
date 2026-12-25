import { describe, expect, it } from "vitest";
import { acceleratorFromEvent, keyName, modifiersPreview, type KeyLike } from "./shortcut";

function ev(code: string, mods: Partial<KeyLike> = {}): KeyLike {
  return { key: "", code, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...mods };
}

describe("keyName", () => {
  it("simplifica letras e números", () => {
    expect(keyName("KeyT")).toBe("T");
    expect(keyName("Digit7")).toBe("7");
    expect(keyName("F8")).toBe("F8");
    expect(keyName("ArrowUp")).toBe("ArrowUp");
  });
});

describe("acceleratorFromEvent", () => {
  it("monta o acelerador", () => {
    expect(acceleratorFromEvent(ev("KeyT", { ctrlKey: true, altKey: true }))).toBe(
      "CommandOrControl+Alt+T",
    );
    expect(acceleratorFromEvent(ev("KeyD", { metaKey: true, shiftKey: true }))).toBe(
      "Super+Shift+D",
    );
  });

  it("espera a tecla principal enquanto só há modificadores", () => {
    expect(acceleratorFromEvent(ev("ControlLeft", { ctrlKey: true }))).toBeNull();
    expect(acceleratorFromEvent(ev("AltRight", { altKey: true }))).toBeNull();
    expect(acceleratorFromEvent(ev(""))).toBeNull();
  });
});

describe("modifiersPreview", () => {
  it("mostra os modificadores seguros", () => {
    expect(modifiersPreview(ev("ControlLeft", { ctrlKey: true, altKey: true }))).toBe(
      "Ctrl+Alt+…",
    );
    expect(modifiersPreview(ev("KeyA"))).toBe("");
  });
});
