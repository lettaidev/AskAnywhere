import type { ApiFormat } from "./settings-client";

// Starting points for the provider form. A preset only fills fields; every field stays
// editable, and the same config shape serves cloud and local servers.

export interface Preset {
  id: string;
  /** Proper name (not translated); empty for Custom. */
  name: string;
  apiFormat: ApiFormat;
  baseUrl: string;
  /** Suggested model; empty when the user should pick one (Test connection lists them). */
  model: string;
  /** The server normally needs an API key. */
  needsKey: boolean;
  /** Local servers load models on first use: wait longer for the first token. */
  firstTokenTimeoutSecs: number;
}

const cloud = { needsKey: true, firstTokenTimeoutSecs: 30 };
const local = { needsKey: false, firstTokenTimeoutSecs: 120 };

export const PRESETS: Preset[] = [
  { id: "openai", name: "OpenAI", apiFormat: "openai", baseUrl: "https://api.openai.com/v1", model: "", ...cloud },
  { id: "anthropic", name: "Anthropic", apiFormat: "anthropic", baseUrl: "https://api.anthropic.com", model: "", ...cloud },
  { id: "deepseek", name: "DeepSeek", apiFormat: "openai", baseUrl: "https://api.deepseek.com", model: "deepseek-flash", ...cloud },
  {
    id: "deepseek-anthropic",
    name: "DeepSeek",
    apiFormat: "anthropic",
    baseUrl: "https://api.deepseek.com/anthropic",
    model: "deepseek-flash",
    ...cloud,
  },
  { id: "openrouter", name: "OpenRouter", apiFormat: "openai", baseUrl: "https://openrouter.ai/api/v1", model: "", ...cloud },
  {
    id: "gemini",
    name: "Google Gemini",
    apiFormat: "openai",
    baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai",
    model: "",
    ...cloud,
  },
  { id: "ollama", name: "Ollama", apiFormat: "openai", baseUrl: "http://localhost:11434/v1", model: "llama3.2", ...local },
  { id: "lmstudio", name: "LM Studio", apiFormat: "openai", baseUrl: "http://localhost:1234/v1", model: "", ...local },
  { id: "custom", name: "", apiFormat: "openai", baseUrl: "", model: "", ...cloud, needsKey: false },
];

/**
 * The URL requests go to (mirrors the Rust protocols): OpenAI format appends
 * `/chat/completions` to a versioned base; Anthropic format appends `/v1/messages` to an
 * unversioned base (a pasted trailing `/v1` is dropped).
 */
export function endpointPreview(apiFormat: ApiFormat, baseUrl: string): string {
  const base = baseUrl.trim().replace(/\/+$/, "");
  if (!base) return "";
  if (apiFormat === "openai") return `${base}/chat/completions`;
  return `${base.replace(/\/v1$/, "")}/v1/messages`;
}

/** `http://localhost…` / `127.x` / `[::1]`: a server on this computer (key usually optional). */
export function isLocalUrl(baseUrl: string): boolean {
  try {
    const host = new URL(baseUrl.trim()).hostname.toLowerCase();
    return host === "localhost" || host.startsWith("127.") || host === "[::1]";
  } catch {
    return false;
  }
}
