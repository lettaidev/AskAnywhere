import { invoke } from "@tauri-apps/api/core";
import { type LanguagePref, setLanguage } from "./i18n";

// Interface language and theme from settings, for every window (`ui_prefs` is granted to
// the popup and the settings window). The theme is a `data-theme` attribute that
// theme.css reads; "system" removes it and follows Windows.

export type ThemePref = "system" | "light" | "dark";

export interface UiPrefs {
  language: LanguagePref;
  theme: ThemePref;
}

export const uiPrefs = () => invoke<UiPrefs>("ui_prefs");

export function applyTheme(theme: ThemePref) {
  const root = document.documentElement;
  if (theme === "system") delete root.dataset.theme;
  else root.dataset.theme = theme;
}

export function applyPrefs(prefs: UiPrefs) {
  setLanguage(prefs.language);
  applyTheme(prefs.theme);
}
