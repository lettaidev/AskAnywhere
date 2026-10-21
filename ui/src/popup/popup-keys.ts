import { popupDismiss } from "../lib/ipc";

/** Popup keyboard handling. Returns true when the key was consumed. */
export function handlePopupKey(event: Pick<KeyboardEvent, "key" | "isComposing">): boolean {
  // Esc during IME composition (e.g. Vietnamese Telex) cancels the composition, not the popup.
  if (event.isComposing) return false;
  if (event.key === "Escape") {
    popupDismiss().catch((error: unknown) => console.error("popup_dismiss failed", error));
    return true;
  }
  return false;
}
