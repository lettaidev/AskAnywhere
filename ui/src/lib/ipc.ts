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
