import { messageKey, t } from "../lib/i18n";
import type { SessionView } from "../lib/ipc";

/** What the popup says about the selection it read (or why it could not read one). */
export function captureStatus(view: SessionView | null): string {
  switch (view?.capture) {
    case undefined:
      return "";
    case "capturing":
      return t("capture.capturing");
    case "selected":
      return t("capture.selected");
    case "empty":
      return t("capture.empty");
    case "unsupported":
      return t(messageKey(`unsupported.${view.captureDetail}`, "unsupported.noTarget"));
  }
}
