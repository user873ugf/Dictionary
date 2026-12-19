// Pronúncia: áudio gravado do Wikimedia Commons (baixado uma vez e guardado
// no cache pelo Rust) e, sem ele, a voz do sistema (offline no Windows e no
// macOS).
import { pronunciationAudio, type Language, type LookupResult } from "./api";

export interface Spoken {
  /** Texto falado pela voz do sistema quando não há áudio. */
  text: string;
  language: Language;
  ipa: string | null;
  audioUrl: string | null;
}

// Sotaques preferidos quando a palavra tem vários áudios.
const PREFERRED_TAGS: Record<Language, string[]> = {
  en: ["US", "General American", "General-American"],
  pt: ["Brazil", "Brasil", "São Paulo", "Rio de Janeiro"],
};

function score(tags: string[], language: Language): number {
  const preferred = PREFERRED_TAGS[language];
  return tags.some((t) => preferred.some((p) => t.toLowerCase().includes(p.toLowerCase()))) ? 1 : 0;
}

/**
 * Pronúncia da palavra buscada, tirada dos verbetes da própria palavra
 * (não do lema: "went" não pode tocar o áudio de "go"). Prefere o idioma
 * em que a palavra foi achada e o sotaque americano/brasileiro.
 */
export function pickPronunciation(text: string, results: LookupResult[]): Spoken | null {
  const word = text.trim();
  if (!word) return null;
  const key = word.toLowerCase();
  let best: { spoken: Spoken; rank: number } | null = null;
  for (const r of results) {
    for (const e of r.entries) {
      if (e.word.toLowerCase() !== key) continue;
      for (const p of e.pronunciations) {
        if (!p.ipa && !p.audio_url) continue;
        // Áudio vale mais que sotaque; sotaque mais que só IPA.
        const rank = (p.audio_url ? 2 : 0) + score(p.tags, r.language);
        if (!best || rank > best.rank) {
          best = {
            spoken: { text: word, language: r.language, ipa: p.ipa, audioUrl: p.audio_url },
            rank,
          };
        }
      }
    }
  }
  if (best) {
    // Mantém o IPA mesmo que o melhor áudio venha sem ele.
    if (!best.spoken.ipa) {
      const language = best.spoken.language;
      const withIpa = results
        .filter((r) => r.language === language)
        .flatMap((r) => r.entries)
        .filter((e) => e.word.toLowerCase() === key)
        .flatMap((e) => e.pronunciations)
        .filter((p) => p.ipa);
      const ipa = (withIpa.find((p) => score(p.tags, language) > 0) ?? withIpa[0])?.ipa;
      best.spoken.ipa = ipa ?? null;
    }
    return best.spoken;
  }
  const found = results.find((r) => r.entries.length > 0);
  return found ? { text: word, language: found.language, ipa: null, audioUrl: null } : null;
}

const VOICE_LANG: Record<Language, string> = { en: "en-US", pt: "pt-BR" };

export function canUseVoice(): boolean {
  return typeof window !== "undefined" && "speechSynthesis" in window;
}

/** Fala com a voz do sistema. Rejeita se não houver voz. */
export function speakWithVoice(text: string, language: Language): Promise<void> {
  return new Promise((resolve, reject) => {
    if (!canUseVoice()) {
      reject(new Error("Este sistema não tem voz para leitura."));
      return;
    }
    const synth = window.speechSynthesis;
    synth.cancel();
    const u = new SpeechSynthesisUtterance(text);
    u.lang = VOICE_LANG[language];
    const voice = synth
      .getVoices()
      .find((v) => v.lang.replace("_", "-").toLowerCase().startsWith(VOICE_LANG[language].toLowerCase()));
    if (voice) u.voice = voice;
    u.onend = () => resolve();
    u.onerror = (e) => reject(new Error(e.error));
    synth.speak(u);
  });
}

let current: HTMLAudioElement | null = null;

function mimeOf(url: string): string {
  if (/\.mp3$/i.test(url)) return "audio/mpeg";
  if (/\.wav$/i.test(url)) return "audio/wav";
  if (/\.opus$/i.test(url)) return "audio/ogg; codecs=opus";
  return "audio/ogg";
}

async function playUrl(url: string): Promise<void> {
  const bytes = await pronunciationAudio(url);
  const blob = new Blob([bytes], { type: mimeOf(url) });
  const src = URL.createObjectURL(blob);
  current?.pause();
  const audio = new Audio(src);
  current = audio;
  await new Promise<void>((resolve, reject) => {
    audio.onended = () => resolve();
    audio.onerror = () => reject(new Error("O sistema não conseguiu tocar o áudio."));
    audio.play().catch(reject);
  }).finally(() => URL.revokeObjectURL(src));
}

/**
 * Toca a pronúncia: o áudio gravado, se houver e der certo; senão a voz do
 * sistema. Resolve com o que foi usado.
 */
export async function speak(spoken: Spoken): Promise<"audio" | "voice"> {
  if (spoken.audioUrl) {
    try {
      await playUrl(spoken.audioUrl);
      return "audio";
    } catch (e) {
      if (!canUseVoice()) throw e;
    }
  }
  await speakWithVoice(spoken.text, spoken.language);
  return "voice";
}

/** Pronúncia de um verbete (para o 🔊 ao lado de cada verbete). */
export function entrySpoken(
  entry: LookupResult["entries"][number],
  language: Language,
): Spoken | null {
  return pickPronunciation(entry.word, [
    {
      language,
      query: entry.word,
      corrected: null,
      entries: [entry],
      inflections: [],
      suggestions: [],
      elapsed_us: 0,
    },
  ]);
}
