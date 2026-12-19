import { describe, expect, it } from "vitest";
import type { Entry, LookupResult, Pronunciation } from "./api";
import { pickPronunciation } from "./speech";

const p = (ipa: string | null, audio_url: string | null, tags: string[] = []): Pronunciation => ({
  ipa,
  audio_url,
  tags,
});

const entry = (word: string, pronunciations: Pronunciation[]): Entry => ({
  id: Math.random(),
  word,
  pos: "verb",
  pos_title: null,
  etymology: null,
  tags: [],
  is_form_of: false,
  match: "exact",
  senses: [],
  pronunciations,
  synonyms: [],
  antonyms: [],
  translations: [],
  thesaurus: [],
});

const result = (language: "en" | "pt", entries: Entry[]): LookupResult => ({
  language,
  query: entries[0]?.word ?? "",
  corrected: null,
  entries,
  inflections: [],
  suggestions: [],
  elapsed_us: 0,
});

const UK = "https://upload.wikimedia.org/x/En-uk-go.ogg";
const US = "https://upload.wikimedia.org/x/En-us-go.ogg";

describe("pickPronunciation", () => {
  it("prefere áudio e sotaque americano", () => {
    const r = result("en", [
      entry("go", [p("/ɡəʊ/", null, ["UK"]), p(null, UK, ["UK"]), p("/ɡoʊ/", US, ["US"])]),
    ]);
    expect(pickPronunciation("go", [r])).toEqual({
      text: "go",
      language: "en",
      ipa: "/ɡoʊ/",
      audioUrl: US,
    });
  });

  it("guarda o IPA (americano, se houver) mesmo quando o áudio vem sem ele", () => {
    const r = result("en", [
      entry("go", [p("/ɡəʊ/", null, ["UK"]), p("/ɡoʊ/", null, ["US"]), p(null, US, ["US"])]),
    ]);
    expect(pickPronunciation("go", [r])?.ipa).toBe("/ɡoʊ/");
    expect(pickPronunciation("go", [r])?.audioUrl).toBe(US);
  });

  it("não usa a pronúncia do lema para uma flexão", () => {
    // "went" achou o verbete de "go": sem áudio próprio, vai para a voz do sistema.
    const r = result("en", [entry("go", [p("/ɡoʊ/", US, ["US"])])]);
    expect(pickPronunciation("went", [r])).toEqual({
      text: "went",
      language: "en",
      ipa: null,
      audioUrl: null,
    });
  });

  it("usa o idioma em que a palavra foi achada", () => {
    const pt = result("pt", [entry("fazer", [p("/faˈzeɾ/", null, ["Brasil"])])]);
    const en = result("en", []);
    expect(pickPronunciation("fazer", [en, pt])?.language).toBe("pt");
  });

  it("não devolve nada sem verbetes", () => {
    expect(pickPronunciation("xyz", [result("en", [])])).toBeNull();
    expect(pickPronunciation("  ", [])).toBeNull();
  });
});
