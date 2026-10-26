import { messageKey, t } from "../lib/i18n";
import type { SessionView } from "../lib/ipc";

/** What the popup says about the selection or screen area it has (or why it has none). */
export function captureStatus(view: SessionView | null): string {
  switch (view?.capture) {
    case undefined:
      return "";
    case "capturing":
      return t("capture.capturing");
    case "selected":
      return t("capture.selected");
    case "screen":
      return t("capture.screen");
    case "empty":
      return t("capture.empty");
    case "unsupported":
      return t(messageKey(`unsupported.${view.captureDetail}`, "unsupported.noTarget"));
  }
}
