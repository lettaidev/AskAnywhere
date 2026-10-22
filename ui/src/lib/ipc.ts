import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

// Typed wrappers for app commands and events. Command names must match `APP_COMMANDS` in
// src-tauri/build.rs, and each window may only call what its capability file grants.

/** Popup hides itself. */
export function popupDismiss(): Promise<void> {
  return invoke<void>("popup_dismiss");
}

/** First painted frame after show `seq` (0 = initial page load), for latency measurement. */
export function popupFramePresented(seq: number, hasFocus: boolean): Promise<void> {
  return invoke<void>("popup_frame_presented", { seq, hasFocus });
}

export type CaptureStatus = "none" | "capturing" | "selected" | "empty" | "unsupported";

/** Captured selection and result (Rust `CaptureView`). Holds user text: never log it. */
export interface CaptureView {
  seq: number;
  status: CaptureStatus;
  /** Capture method (`uia`/`clipboard`) or unsupported reason. */
  detail: string | null;
  selection: string | null;
  result: string | null;
  /** False in terminals, where results are Copy-only. */
  pasteAllowed: boolean;
}

export function popupCaptureState(): Promise<CaptureView> {
  return invoke<CaptureView>("popup_capture_state");
}

export type ApplyMode = "replace" | "insertBelow";

/** Pastes the result into the source app; the popup hides when the paste starts. */
export function popupApply(mode: ApplyMode): Promise<void> {
  return invoke<void>("popup_apply", { mode });
}

/** Popup became visible; the selection is being read (no focus yet). */
export function onPopupCapturing(handler: (seq: number) => void): Promise<UnlistenFn> {
  return listen<{ seq: number }>("popup-capturing", (event) => handler(event.payload.seq));
}

/** Payload of the `popup-apply-failed` event: paste did not start, popup stays. */
export interface ApplyFailed {
  seq: number;
  outcome: string;
}

export function onPopupApplyFailed(handler: (payload: ApplyFailed) => void): Promise<UnlistenFn> {
  return listen<ApplyFailed>("popup-apply-failed", (event) => handler(event.payload));
}

/** Payload of the `popup-shown` event (Rust `PopupShown`). */
export interface PopupShown {
  seq: number;
  /** False when activation could not be verified: show the "click to focus" state. */
  focused: boolean;
}

export function onPopupShown(handler: (payload: PopupShown) => void): Promise<UnlistenFn> {
  return listen<PopupShown>("popup-shown", (event) => handler(event.payload));
}

/** Popup was hidden by any path (Esc, hotkey, Alt+F4): drop UI state. */
export function onPopupHidden(handler: () => void): Promise<UnlistenFn> {
  return listen("popup-hidden", () => handler());
}
