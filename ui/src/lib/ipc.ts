import { invoke } from "@tauri-apps/api/core";

// Typed wrappers for app commands. Command names must match `APP_COMMANDS` in
// src-tauri/build.rs, and each window may only call what its capability file grants.

/** Popup hides itself. */
export function popupDismiss(): Promise<void> {
  return invoke<void>("popup_dismiss");
}
