import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { reportFirstFrame } from "./popup-frame-report";

describe("reportFirstFrame", () => {
  beforeEach(() => invoke.mockClear());

  it("reports only after the second animation frame, with seq and focus state", () => {
    const frames: Array<() => void> = [];
    const onFocusChecked = vi.fn();
    reportFirstFrame(7, () => true, onFocusChecked, (cb) => frames.push(cb));

    expect(invoke).not.toHaveBeenCalled();
    frames.shift()?.();
    expect(invoke).not.toHaveBeenCalled();
    frames.shift()?.();
    expect(invoke).toHaveBeenCalledExactlyOnceWith("popup_frame_presented", {
      seq: 7,
      hasFocus: true,
    });
    expect(onFocusChecked).toHaveBeenCalledExactlyOnceWith(true);
  });

  it("passes a missing webview focus to the caller so the UI can show the hint", () => {
    const onFocusChecked = vi.fn();
    reportFirstFrame(8, () => false, onFocusChecked, (cb) => cb());
    expect(onFocusChecked).toHaveBeenCalledExactlyOnceWith(false);
  });
});
