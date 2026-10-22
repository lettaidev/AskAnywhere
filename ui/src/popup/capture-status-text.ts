import type { CaptureView } from "../lib/ipc";

const UNSUPPORTED: Record<string, string> = {
  noTarget: "No app window to read from",
  blocked: "This app is blocked (password manager)",
  elevated: "This app runs as administrator; AskAnywhere can't read or paste there",
  passwordField: "Password fields are never read",
  clipboardUnsafe: "Clipboard is busy; selection not read to keep your clipboard safe",
};

const APPLY_FAILED: Record<string, string> = {
  targetUnavailable: "The app window is gone. Use Copy instead.",
  clipboardBusy: "Clipboard is busy. Use Copy instead.",
  refusedUnsafe: "Paste refused for safety (terminal or administrator app). Use Copy instead.",
};

/** One-line status for the capture state (no user text). */
export function captureStatusText(view: CaptureView | null): string {
  switch (view?.status) {
    case undefined:
    case "none":
      return "";
    case "capturing":
      return "Reading selection…";
    case "selected": {
      const method = view.detail === "uia" ? "UI Automation" : "clipboard";
      const copyOnly = view.pasteAllowed ? "" : " · terminal: Copy only";
      return `Selection read via ${method}${copyOnly}`;
    }
    case "empty":
      return "No text selected";
    case "unsupported":
      return UNSUPPORTED[view.detail ?? ""] ?? "Can't read from this app";
  }
}

export function applyFailedText(outcome: string): string {
  return APPLY_FAILED[outcome] ?? "Paste failed. Use Copy instead.";
}
