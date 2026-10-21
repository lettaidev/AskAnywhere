import { popupDismiss } from "../lib/ipc";

/** Popup keyboard handling. Returns true when the key was consumed. */
export function handlePopupKey(event: Pick<KeyboardEvent, "key">): boolean {
  // Esc always hides the popup at once, even mid IME composition (the composition is
  // discarded with the prompt). The app keeps running in the background.
  if (event.key === "Escape") {
    popupDismiss().catch((error: unknown) => console.error("popup_dismiss failed", error));
    return true;
  }
  return false;
}
