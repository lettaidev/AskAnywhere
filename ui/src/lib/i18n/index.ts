import en from "./en.json";
import vi from "./vi.json";

// UI strings. Every visible string comes from here; `vi.json` and `en.json` have the same
// keys (checked by the test). Language follows the Windows display language until the
// language setting exists.

export type Language = "vi" | "en";
export type MessageKey = keyof typeof en;

const dictionaries: Record<Language, Record<MessageKey, string>> = { en, vi };

export const language: Language = navigator.language.toLowerCase().startsWith("vi")
  ? "vi"
  : "en";

/** Message `key` with `{name}` placeholders filled from `params`. */
export function t(key: MessageKey, params: Record<string, string | number> = {}): string {
  const template = dictionaries[language][key] ?? en[key] ?? key;
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in params ? String(params[name]) : match,
  );
}

/** `key` if it exists in the dictionaries, else `fallback` (for codes sent by Rust). */
export function messageKey(key: string, fallback: MessageKey): MessageKey {
  return key in en ? (key as MessageKey) : fallback;
}

export { dictionaries };
