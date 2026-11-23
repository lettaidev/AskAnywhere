import type { LanguagePref } from "../lib/i18n";
import type { ThemePref } from "../lib/ui-prefs";

// The launch screen has no IPC for preferences: Rust passes them in the URL fragment as
// `lang=…&theme=…[&hotkey=…]` (form-encoded). Unknown values fall back to "system".

export interface LaunchParams {
  language: LanguagePref;
  theme: ThemePref;
  /** The main hotkey, only while pressing it opens the popup. */
  hotkey: string | null;
}

const LANGUAGES: readonly LanguagePref[] = ["system", "vi", "en"];
const THEMES: readonly ThemePref[] = ["system", "light", "dark"];

function oneOf<T extends string>(value: string | null, allowed: readonly T[], fallback: T): T {
  return allowed.find((item) => item === value) ?? fallback;
}

/** Parses `location.hash` (with or without the leading `#`). */
export function parseLaunchParams(hash: string): LaunchParams {
  const params = new URLSearchParams(hash.replace(/^#/, ""));
  const hotkey = params.get("hotkey")?.trim();
  return {
    language: oneOf(params.get("lang"), LANGUAGES, "system"),
    theme: oneOf(params.get("theme"), THEMES, "system"),
    hotkey: hotkey ? hotkey : null,
  };
}
