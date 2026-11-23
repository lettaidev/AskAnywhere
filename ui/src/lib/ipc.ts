import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

// Typed wrappers for app commands and events. Command names must match `APP_COMMANDS` in
// src-tauri/build.rs, and each window may only call what its capability file grants.
// Session commands take the session id; Rust ignores calls for a closed or older session.

/** Launch screen only: closes it (a click on it). */
export const closeLaunchScreen = () => invoke<void>("close_launch_screen");

/** First painted frame after show `seq` (0 = initial page load), for latency measurement. */
export function popupFramePresented(seq: number, hasFocus: boolean): Promise<void> {
  return invoke<void>("popup_frame_presented", { seq, hasFocus });
}

export type SessionState =
  | "none"
  | "capturing"
  | "selecting"
  | "ready"
  | "streaming"
  | "done"
  | "failed"
  | "stopped"
  | "applying";

export type ApplyAction = "replace" | "insertBelow" | "copy";

export interface ErrorView {
  /**
   * `noProvider`, `keyUnavailable`, `invalidUrl`, `connect`, `timeout`, `invalidKey`, `quota`,
   * `modelNotFound`, `contextTooLong`, `badRequest`, `endpointNotFound`, `server`, `http`,
   * `stream`, `badResponse`, `cutOff`, `contentBlocked`, …
   */
  code: string;
  status: number | null;
  /** The provider's own message: show as text, never log. */
  detail: string | null;
}

/** The open session (Rust `SessionView`). Holds user and AI text: never log it. */
export interface SessionView {
  sessionId: number;
  state: SessionState;
  capture: "capturing" | "selected" | "screen" | "empty" | "unsupported";
  /** Capture method (`uia`/`clipboard`) or unsupported reason. */
  captureDetail: string | null;
  selection: string | null;
  /** Preview of the screen area (`data:image/jpeg;base64,…`); only for `capture: "screen"`. */
  image: string | null;
  truncated: boolean;
  /** The limit a long selection was cut to (characters). */
  inputLimit: number;
  /** Commands and prompts are off (password managers, password fields). */
  locked: boolean;
  /** Replace / Insert below allowed (not in terminals or administrator apps). */
  pasteAllowed: boolean;
  /** The user went back to the app: Replace will copy instead. */
  interacted: boolean;
  /** Why Replace is off for this answer (`objectInSelection`, `multiLineInCell`, `screenArea`). */
  replaceBlocked: string | null;
  /** Why Insert below is off (`insertInCell`). */
  insertBlocked: string | null;
  /** Command ids shown first for this app. */
  pinned: string[];
  run: number;
  answer: string;
  error: ErrorView | null;
  defaultAction: ApplyAction;
}

/** A command that is on, in the user's order (Alt+1..9 = the first nine). */
export interface CommandView {
  id: string;
  /** The user's emoji; empty: the built-in's `icon` (custom commands: "" too). */
  emoji: string;
  icon: string;
  /** The user's name; null: the built-in's own (`nameVi`/`nameEn`). */
  name: string | null;
  nameVi: string;
  nameEn: string;
  defaultAction: ApplyAction | "view";
}

/** One model of one provider, as the popup's model picker lists it. */
export interface ModelChoice {
  providerId: string;
  providerName: string;
  model: string;
}

/** A model picked in the popup; null: Auto (the command's own or the default model). */
export type ModelPick = Pick<ModelChoice, "providerId" | "model"> | null;

/** The provider for typed prompts, for the popup (no URL, no key). */
export interface ProviderStatus {
  configured: boolean;
  name: string | null;
  /** The default provider's default model (what Auto uses for a typed prompt). */
  model: string | null;
  /** Every model of every provider, in Settings order. */
  choices: ModelChoice[];
  /** The model last picked in the popup, while still listed: new popups start on it. */
  savedPick: ModelPick;
  /** Settings file unusable until reset in the settings window. */
  readOnly: boolean;
}

export const sessionView = () => invoke<SessionView>("session_view");
export const sessionCommands = () => invoke<CommandView[]>("session_commands");
// Every run takes the popup's model pick (null: Auto).
export const runCommand = (sessionId: number, commandId: string, model: ModelPick) =>
  invoke<void>("run_command", { sessionId, commandId, model });
export const sendPrompt = (sessionId: number, text: string, model: ModelPick) =>
  invoke<void>("send_prompt", { sessionId, text, model });
export const followUp = (sessionId: number, text: string, model: ModelPick) =>
  invoke<void>("follow_up", { sessionId, text, model });
export const regenerate = (sessionId: number, model: ModelPick) =>
  invoke<void>("regenerate", { sessionId, model });
export const stop = (sessionId: number) => invoke<void>("stop", { sessionId });
export const apply = (sessionId: number, action: ApplyAction) =>
  invoke<void>("apply", { sessionId, action });
export const closePopup = (sessionId: number) => invoke<void>("close_popup", { sessionId });
export const openLink = (url: string) => invoke<void>("open_link", { url });
export const providerStatus = () => invoke<ProviderStatus>("provider_status");
/** Closes the popup and opens the settings window (provider setup). */
export const openSettings = () => invoke<void>("open_settings");
export const quitApp = () => invoke<void>("quit_app");
/** Closes the popup and starts the screen-area overlay on the popup's target app. */
export const captureScreenArea = (sessionId: number) =>
  invoke<void>("capture_screen_area", { sessionId });
/** Saves the popup's model pick (null: Auto) for the next popups. */
export const modelPickSave = (model: ModelPick) => invoke<void>("model_pick_save", { model });

function on<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  return listen<T>(event, (e) => handler(e.payload));
}

/** Popup became visible; the selection is being read (no focus yet). */
export const onPopupCapturing = (handler: (p: { seq: number }) => void) =>
  on("popup-capturing", handler);
/** Popup ready; `focused` false when activation could not be verified. */
export const onPopupShown = (handler: (p: { seq: number; focused: boolean }) => void) =>
  on("popup-shown", handler);
/** Popup was hidden by any path: drop UI state. */
export const onPopupHidden = (handler: () => void) => on<null>("popup-hidden", () => handler());
/** Settings changed in the settings window: reload commands, language and theme. */
export const onSettingsChanged = (handler: () => void) =>
  on<null>("settings:changed", () => handler());

export const onChunk = (handler: (p: { sessionId: number; run: number; text: string }) => void) =>
  on("session:chunk", handler);
/** The model is reasoning before its answer (until the first piece). */
export const onThinking = (handler: (p: { sessionId: number; run: number }) => void) =>
  on("session:thinking", handler);
export const onDone = (handler: (p: { sessionId: number; run: number }) => void) =>
  on("session:done", handler);
export const onError = (
  handler: (p: { sessionId: number; run: number; error: ErrorView }) => void,
) => on("session:error", handler);
/** Apply left everything unchanged (`copiedInstead`, `copyFailed`, paste outcomes). */
export const onApplyNotice = (handler: (p: { sessionId: number; outcome: string }) => void) =>
  on("session:apply-notice", handler);
