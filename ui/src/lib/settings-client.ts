import { invoke } from "@tauri-apps/api/core";
import type { ErrorView } from "./ipc";

// Typed wrappers for the settings window's commands (granted to that window only, see
// src-tauri/capabilities/settings.json). Keys go in, never out: providers report `hasKey`.
// Refusals reject with an error code string; Test connection rejects with an `ErrorView`.

export type ApiFormat = "openai" | "anthropic";

/** A provider as the form edits it (`id` null for a new one). */
export interface ProviderInput {
  id: string | null;
  name: string;
  apiFormat: ApiFormat;
  baseUrl: string;
  model: string;
  streaming: boolean;
  firstTokenTimeoutSecs: number;
  maxTokens: number;
}

export interface ProviderView extends ProviderInput {
  id: string;
  hasKey: boolean;
}

export interface ProvidersView {
  providers: ProviderView[];
  defaultId: string | null;
  /** Settings file unusable: nothing can be saved until it is reset. */
  readOnly: boolean;
}

/** What happens to the saved key. */
export type KeyInput = { kind: "keep" } | { kind: "replace"; value: string } | { kind: "clear" };

export interface TestView {
  /** Model names, or null when the server lists none (a small request succeeded). */
  models: string[] | null;
}

export const providersList = () => invoke<ProvidersView>("providers_list");
/** Resolves with the provider id. */
export const providerUpsert = (provider: ProviderInput, key: KeyInput) =>
  invoke<string>("provider_upsert", { provider, key });
export const providerDelete = (id: string) => invoke<void>("provider_delete", { id });
export const providerSetDefault = (id: string) => invoke<void>("provider_set_default", { id });
export const providerTest = (provider: ProviderInput, key: KeyInput) =>
  invoke<TestView>("provider_test", { provider, key });
/** Replaces an unusable settings file with defaults (after the user confirmed). */
export const settingsReset = () => invoke<void>("settings_reset");

export function isErrorView(value: unknown): value is ErrorView {
  return typeof value === "object" && value !== null && "code" in value;
}
