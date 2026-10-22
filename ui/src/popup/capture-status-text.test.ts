import { describe, expect, it } from "vitest";
import type { CaptureView } from "../lib/ipc";
import { applyFailedText, captureStatusText } from "./capture-status-text";

function view(status: CaptureView["status"], detail: string | null = null): CaptureView {
  return { seq: 1, status, detail, selection: null, result: null, pasteAllowed: true };
}

describe("captureStatusText", () => {
  it("describes each capture state", () => {
    expect(captureStatusText(null)).toBe("");
    expect(captureStatusText(view("capturing"))).toBe("Reading selection…");
    expect(captureStatusText(view("selected", "uia"))).toBe("Selection read via UI Automation");
    expect(captureStatusText(view("selected", "clipboard"))).toBe("Selection read via clipboard");
    expect(captureStatusText(view("empty"))).toBe("No text selected");
  });

  it("marks terminal selections as Copy only", () => {
    const terminal = { ...view("selected", "uia"), pasteAllowed: false };
    expect(captureStatusText(terminal)).toBe("Selection read via UI Automation · terminal: Copy only");
  });

  it("explains unsupported reasons, with a fallback for unknown ones", () => {
    expect(captureStatusText(view("unsupported", "passwordField"))).toBe(
      "Password fields are never read",
    );
    expect(captureStatusText(view("unsupported", "somethingNew"))).toBe("Can't read from this app");
  });
});

describe("applyFailedText", () => {
  it("maps paste outcomes and falls back for unknown ones", () => {
    expect(applyFailedText("targetUnavailable")).toBe("The app window is gone. Use Copy instead.");
    expect(applyFailedText("other")).toBe("Paste failed. Use Copy instead.");
  });
});
