// Corretor no PC inteiro (fase 8B). Espelha `src-tauri/src/monitor.rs`.
import { invoke } from "@tauri-apps/api/core";
import type { GrammarIssue } from "./grammar";

export type SkipReason =
  | "password"
  | "sensitive"
  | "excluded_app"
  | "terminal"
  | "own_app"
  | "read_only"
  | "not_editable"
  | "no_text"
  | "too_long";

export type Watch =
  | { state: "off" }
  | { state: "paused" }
  | { state: "unsupported"; message: string }
  | { state: "idle" }
  | {
      state: "skipped";
      app: string | null;
      reason: SkipReason;
      message: string;
    }
  | {
      state: "watching";
      app: string;
      control: string;
      /** Erros na última verificação deste texto. */
      errors: number;
      /** Erros marcados na tela agora. */
      marked: number;
      /** O programa informa a posição das palavras (sem isso, só há o selo). */
      positions: boolean;
    }
  | { state: "checking"; app: string }
  | { state: "error"; message: string };

/** O plugin do Hyprland que desenha as marcas nas janelas. */
export type MarksStatus =
  | { state: "off" }
  | { state: "building" }
  | { state: "ready" }
  | { state: "error"; message: string };

export type MonitorStatus = Watch & {
  enabled: boolean;
  paused: boolean;
  marks: MarksStatus;
};

/** Uma verificação do corretor global, sem o texto nem as frases. */
export interface MonitorResult {
  app: string;
  control: string;
  at_ms: number;
  elapsed_ms: number;
  chars: number;
  languages: (string | null)[];
  issues: GrammarIssue[];
}

export function monitorStatus(): Promise<MonitorStatus> {
  return invoke<MonitorStatus>("monitor_status");
}

export function monitorSetPaused(paused: boolean): Promise<MonitorStatus> {
  return invoke<MonitorStatus>("monitor_set_paused", { paused });
}

/** A mesma opção das Configurações, salva na hora. */
export function monitorSetEnabled(enabled: boolean): Promise<void> {
  return invoke("monitor_set_enabled", { enabled });
}

export function monitorRecheck(): Promise<void> {
  return invoke("monitor_recheck");
}

/** Liga de novo o plugin das marcas, depois de um erro. */
export function marksRetry(): Promise<void> {
  return invoke("marks_retry");
}

/** Frase curta sobre o estado, para o modo de teste. */
export function describeStatus(s: MonitorStatus): string {
  switch (s.state) {
    case "off":
      return "Desligado. Ligue para marcar os erros em qualquer programa enquanto você escreve.";
    case "paused":
      return "Pausado.";
    case "unsupported":
      return s.message;
    case "idle":
      return "Nenhum campo em foco.";
    case "skipped":
      return `${s.app ? `${s.app}: ` : ""}${s.message}.`;
    case "watching": {
      const base = `Lendo ${s.app} (${s.control}).`;
      if (!s.errors) return `${base} Verifica quando você para de digitar.`;
      const errors = s.errors === 1 ? "1 erro" : `${s.errors} erros`;
      if (s.marks.state !== "ready") return `${base} ${errors}.`;
      if (!s.positions)
        return `${base} ${errors}, só com o selo: este app não informa a posição das palavras.`;
      return `${base} ${errors}, ${s.marked} marcado${s.marked === 1 ? "" : "s"} na tela.`;
    }
    case "checking":
      return `Verificando o texto em ${s.app}…`;
    case "error":
      return s.message;
  }
}

/** Lista de apps (um por linha ou separados por vírgula), sem repetir. */
export function parseAppList(text: string): string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  for (const raw of text.split(/[\n,;]+/)) {
    const name = raw.trim();
    const key = name.toLowerCase().replace(/\.exe$/, "");
    if (!key || seen.has(key)) continue;
    seen.add(key);
    out.push(name);
  }
  return out;
}

/** Quantas frases de cada idioma ("Português (Brasil) 2 · não verificadas 1"). */
export function countLanguages(
  languages: (string | null)[],
): Map<string | null, number> {
  const counts = new Map<string | null, number>();
  for (const l of languages) counts.set(l, (counts.get(l) ?? 0) + 1);
  return counts;
}

/** Programas feitos em Chromium e a opção que os deixa informar o texto. */
export interface WebApps {
  enabled: boolean;
  apps: string[];
}

export function webAppsStatus(): Promise<WebApps> {
  return invoke<WebApps>("web_apps_status");
}

export function webAppsSet(enabled: boolean): Promise<WebApps> {
  return invoke<WebApps>("web_apps_set", { enabled });
}
