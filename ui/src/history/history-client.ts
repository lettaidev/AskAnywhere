import { invoke } from "@tauri-apps/api/core";
import { language } from "../lib/i18n";

// Typed wrappers for the history window's commands (granted to that window only, see
// src-tauri/capabilities/history.json). Lists carry previews; full texts come one entry at a
// time. Refusals reject with an error code string.

/** How a command is named: the user's name, or the built-in's in each language. */
export interface CommandLabel {
  /** The user's emoji; empty: the built-in's `icon`. */
  emoji: string;
  icon: string;
  name: string | null;
  nameVi: string | null;
  nameEn: string | null;
}

export interface HistoryItem {
  id: string;
  /** Unix time in milliseconds. */
  ts: number;
  app: string;
  command: CommandLabel | null;
  prompt: string | null;
  input: string | null;
  output: string;
  /** Asked about a screen area (the image itself is never saved). */
  screenArea: boolean;
}

export interface HistoryList {
  /** New answers are being saved. */
  enabled: boolean;
  items: HistoryItem[];
}

export interface HistoryFull {
  prompt: string | null;
  input: string | null;
  output: string;
  /** Asked about a screen area (the image itself is never saved). */
  screenArea: boolean;
}

export const historyList = (query: string) => invoke<HistoryList>("history_list", { query });
export const historyEntry = (id: string) => invoke<HistoryFull>("history_entry", { id });
export const historyCopy = (id: string) => invoke<void>("history_copy", { id });
export const historyDelete = (id: string) => invoke<void>("history_delete", { id });
export const historyClear = () => invoke<void>("history_clear");

/** The command's name in the interface language (null for a typed prompt or a lost one). */
export function commandName(label: CommandLabel | null): string | null {
  if (!label) return null;
  return label.name ?? (language === "vi" ? label.nameVi : label.nameEn);
}
