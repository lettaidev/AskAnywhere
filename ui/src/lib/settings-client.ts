import { invoke } from "@tauri-apps/api/core";
import { messageKey, t, type LanguagePref } from "./i18n";
import type { ErrorView } from "./ipc";
import type { ThemePref } from "./ui-prefs";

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
  /** The default model, one of `models`. */
  model: string;
  /** Every model set up for this provider. */
  models: string[];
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

/** Message for a refusal code from the settings commands. */
export function refusalText(code: unknown): string {
  return t(messageKey(`settings.error.${String(code)}`, "settings.error.notSaved"));
}

// --- General, AI rules, Advanced ---

export interface GeneralView {
  hotkey: string;
  hotkeyDefault: string;
  /** Registered with Windows (false: another app owns it, or paused). */
  hotkeyActive: boolean;
  /** The screen-area hotkey, as the main one. */
  screenHotkey: string;
  screenHotkeyDefault: string;
  screenHotkeyActive: boolean;
  /** Hotkeys are paused from the tray. */
  paused: boolean;
  language: LanguagePref;
  theme: ThemePref;
  closeOnBlur: boolean;
  /** null: the Windows startup entry is unavailable. */
  launchAtStartup: boolean | null;
  aiRules: string;
  aiRulesDefault: string;
  maxInputChars: number;
  maxInputRange: [number, number];
  readOnly: boolean;
}

export type SettingChange =
  | { kind: "language"; value: LanguagePref }
  | { kind: "theme"; value: ThemePref }
  | { kind: "closeOnBlur"; value: boolean }
  | { kind: "aiRules"; value: string | null }
  | { kind: "maxInputChars"; value: number }
  | { kind: "launchAtStartup"; value: boolean }
  | { kind: "shareAppName"; value: boolean }
  | { kind: "captureUiaOnly"; value: boolean }
  | { kind: "historyEnabled"; value: boolean }
  | { kind: "updateCheck"; value: boolean };

export const settingsGeneral = () => invoke<GeneralView>("settings_general");
export const settingSet = (change: SettingChange) => invoke<void>("setting_set", { change });
export type HotkeySlot = "main" | "screen";

/** Resolves with the hotkey as shown ("Ctrl+Alt+K"). */
export const hotkeySet = (hotkey: string, slot: HotkeySlot = "main") =>
  invoke<string>("hotkey_set", { hotkey, slot });

// --- Commands ---

export type CommandAction = "replace" | "insertBelow" | "copy" | "view";

export interface CommandSettingsView {
  id: string;
  builtin: boolean;
  enabled: boolean;
  /** The user's name; null: the built-in's own (`nameVi`/`nameEn`). */
  name: string | null;
  nameVi: string;
  nameEn: string;
  /** The user's emoji; empty: the built-in's `icon` (custom commands: "" too). */
  emoji: string;
  icon: string;
  instruction: string;
  defaultAction: CommandAction;
  answerLanguage: string;
  /** Own hotkey ("Ctrl+Alt+T"; empty: none). */
  hotkey: string;
  /** That hotkey works (false: another app owns it, or the command is off). */
  hotkeyActive: boolean;
  providerId: string | null;
  model: string;
}

export interface CommandsView {
  commands: CommandSettingsView[];
  /** Hotkeys are paused from the tray. */
  paused: boolean;
  readOnly: boolean;
}

/** A command as the editor saves it (`id` null for a new one). */
export interface CommandInput {
  id: string | null;
  enabled: boolean;
  name: string;
  emoji: string;
  instruction: string;
  defaultAction: CommandAction;
  answerLanguage: string;
  /** Own hotkey as recorded or typed; empty: none. Rust checks and formats it. */
  hotkey: string;
  providerId: string | null;
  model: string;
}

export const commandsList = () => invoke<CommandsView>("commands_list");
/** Resolves with the command id. */
export const commandSave = (command: CommandInput) => invoke<string>("command_save", { command });
export const commandDelete = (id: string) => invoke<void>("command_delete", { id });
export const commandSetEnabled = (id: string, enabled: boolean) =>
  invoke<void>("command_set_enabled", { id, enabled });
export const commandsReorder = (ids: string[]) => invoke<void>("commands_reorder", { ids });
/** `all`: custom commands go too. */
export const commandsRestore = (all: boolean) => invoke<void>("commands_restore", { all });

// --- Per-app rules, privacy ---

export type RiskClass = "other" | "chat" | "terminal";
export type NewlineKey = "enter" | "shiftEnter" | "altEnter";
export type CaptureStrategy = "auto" | "uiaOnly" | "clipboardOnly" | "clipboardCtrlShiftC";
export type PasteFormat = "plain" | "rich";

/** An app's rule as the editor saves it. */
export interface AppRuleInput {
  exe: string;
  riskClass: RiskClass;
  newlineKey: NewlineKey;
  captureStrategy: CaptureStrategy;
  pasteFormat: PasteFormat;
  blocked: boolean;
  pinnedCommands: string[];
}

export interface AppRuleView extends AppRuleInput {
  /** Friendly name, when the app is running now. */
  appName: string | null;
  builtin: boolean;
  /** The user changed it. */
  customized: boolean;
}

export interface AppRulesView {
  apps: AppRuleView[];
  readOnly: boolean;
}

export interface RunningApp {
  exe: string;
  appName: string;
}

export interface PrivacyView {
  shareAppName: boolean;
  captureUiaOnly: boolean;
  historyEnabled: boolean;
  readOnly: boolean;
}

/** Deletes the saved answers file (Privacy → Delete history). */
export const historyClear = () => invoke<void>("history_clear");

export interface AppInfo {
  version: string;
  /** Looks for a new version at start and once a day. */
  updateCheck: boolean;
  /** A newer version found by the last check. */
  updateVersion: string | null;
}

export const appInfo = () => invoke<AppInfo>("app_info");
/** Checks now; resolves to the newer version, or null when up to date. */
export const updateCheck = () => invoke<string | null>("update_check");
/** Installs the found update; the app then closes and restarts, so it only ever rejects. */
export const updateInstall = () => invoke<void>("update_install");

export const appRulesList = () => invoke<AppRulesView>("app_rules_list");
export const appRuleSave = (rule: AppRuleInput) => invoke<void>("app_rule_save", { rule });
/** Back to the built-in rule (an app without one leaves the list). */
export const appRuleReset = (exe: string) => invoke<void>("app_rule_reset", { exe });
/** Apps with a window open now (names only). */
export const runningAppsList = () => invoke<RunningApp[]>("running_apps_list");
export const privacyView = () => invoke<PrivacyView>("privacy_view");

// --- Export / import ---

export interface ImportView {
  providers: number;
  commands: number;
  skipped: number;
  /** The file's hotkey is taken by another app; the current one stays. */
  hotkeyKept: boolean;
}

/** False: the user cancelled. */
export const settingsExport = () => invoke<boolean>("settings_export");
/** null: the user cancelled. */
export const settingsImport = () => invoke<ImportView | null>("settings_import");
