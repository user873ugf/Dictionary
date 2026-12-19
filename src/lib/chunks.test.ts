import { describe, expect, it } from "vitest";
import { chunkText, joinChunks } from "./chunks";

describe("chunkText", () => {
  it("deixa um texto curto num pedaço só", () => {
    expect(chunkText("I went home.")).toEqual([{ text: "I went home.", before: "", after: "" }]);
  });

  it("corta entre parágrafos e guarda as quebras de linha", () => {
    const text = "Primeiro parágrafo.\n\nSegundo parágrafo.\nTerceiro.";
    const chunks = chunkText(text, 25);
    expect(chunks.map((c) => c.text)).toEqual([
      "Primeiro parágrafo.",
      "Segundo parágrafo.",
      "Terceiro.",
    ]);
    // Traduzir "igual" devolve o texto original.
    expect(joinChunks(chunks, chunks.map((c) => c.text))).toBe(text);
  });

  it("corta um parágrafo enorme entre frases", () => {
    const text = "One two three. Four five six. Seven eight nine.";
    const chunks = chunkText(text, 20);
    expect(chunks.map((c) => c.text)).toEqual(["One two three.", "Four five six.", "Seven eight nine."]);
    expect(joinChunks(chunks, chunks.map((c) => c.text))).toBe(text);
  });

  it("junta parágrafos pequenos até o limite", () => {
    const chunks = chunkText("a.\nb.\nc.", 100);
    expect(chunks).toHaveLength(1);
    expect(chunks[0].text).toBe("a.\nb.\nc.");
  });

  it("guarda os espaços das pontas", () => {
    const chunks = chunkText("\n\n  Olá.  \n", 100);
    expect(chunks[0]).toEqual({ text: "Olá.", before: "\n\n  ", after: "  \n" });
    expect(joinChunks(chunks, ["Hello."])).toBe("\n\n  Hello.  \n");
  });
});
