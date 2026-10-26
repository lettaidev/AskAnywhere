import { messageKey, t } from "./i18n";
import type { ErrorView } from "./ipc";

/** User-facing text for a request error (the provider's own message is shown apart). */
export function errorText(error: ErrorView): string {
  return t(messageKey(`error.${error.code}`, "error.internal"), { status: error.status ?? 0 });
}

/** Errors fixed in the provider settings (key, URL, model). */
export const SETUP_ERRORS = [
  "noProvider",
  "keyUnavailable",
  "invalidUrl",
  "missingKey",
  "invalidKey",
  "modelNotFound",
  "endpointNotFound",
];

/**
 * The error card offers Provider settings (which closes the popup). A model that can't read
 * images only when it is the only one: with several, the popup's model picker and Retry keep
 * the screen area.
 */
export const offersSetup = (error: ErrorView, models: number) =>
  SETUP_ERRORS.includes(error.code) || (error.code === "imageNotSupported" && models <= 1);
