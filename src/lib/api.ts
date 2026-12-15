// Chamadas ao núcleo Rust. Mantém os tipos espelhados de `src-tauri/src/*.rs`.
import { invoke, isTauri } from "@tauri-apps/api/core";

export type QueryKind = "empty" | "lookup" | "sentence";
export type Action = "translate" | "dictionary";
export type Page = "home" | "settings";

export interface Shortcuts {
  translate: string;
  dictionary: string;
}

export interface Settings {
  shortcuts: Shortcuts;
  target_language: string;
  packs: { source: string; target: string }[];
  data_sources: "open_only" | "allow_licensed";
  autostart: boolean;
}

export interface AppInfo {
  name: string;
  version: string;
  os: string;
  selection_backend: string;
  settings: Settings;
}

export interface Issue {
  field: Action;
  message: string;
}

/** Erros impedem salvar; avisos só informam. */
export interface Report {
  errors: Issue[];
  warnings: Issue[];
}

export interface SettingsView {
  settings: Settings;
  defaults: Settings;
  status: Report;
  autostart_enabled: boolean | null;
  os: string;
}

export interface CaptureResult {
  id: number;
  action: Action;
  text: string | null;
  method: "ui_automation" | "clipboard" | "primary_selection" | null;
  truncated: boolean;
  kind: QueryKind;
  error: string | null;
  elapsed_ms: number;
}

export { isTauri };

export function getAppInfo(): Promise<AppInfo> {
  return invoke<AppInfo>("get_app_info");
}

export function classifyQuery(text: string): Promise<QueryKind> {
  return invoke<QueryKind>("classify_query", { text });
}

export function getSettings(): Promise<SettingsView> {
  return invoke<SettingsView>("get_settings");
}

export function checkShortcuts(shortcuts: Shortcuts): Promise<Report> {
  return invoke<Report>("check_shortcuts", { shortcuts });
}

/** Resolve com os avisos; rejeita com um `Report` de erros. */
export function saveSettings(settings: Settings): Promise<Report> {
  return invoke<Report>("save_settings", { settings });
}

export function setShortcutsPaused(paused: boolean): Promise<void> {
  return invoke("set_shortcuts_paused", { paused });
}

export function getLastCapture(): Promise<CaptureResult | null> {
  return invoke<CaptureResult | null>("get_last_capture");
}

export function hidePopup(): Promise<void> {
  return invoke("hide_popup");
}

export function openMain(page: Page): Promise<void> {
  return invoke("open_main", { page });
}

export function isReport(value: unknown): value is Report {
  return (
    typeof value === "object" &&
    value !== null &&
    Array.isArray((value as Report).errors) &&
    Array.isArray((value as Report).warnings)
  );
}
