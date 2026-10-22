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
