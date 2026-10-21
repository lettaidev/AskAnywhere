import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { handlePopupKey } from "./popup-keys";

describe("handlePopupKey", () => {
  beforeEach(() => invoke.mockClear());

  it("dismisses the popup on Escape via the popup_dismiss command", () => {
    expect(handlePopupKey({ key: "Escape", isComposing: false })).toBe(true);
    expect(invoke).toHaveBeenCalledExactlyOnceWith("popup_dismiss");
  });

  it("leaves Escape to the IME while composing", () => {
    expect(handlePopupKey({ key: "Escape", isComposing: true })).toBe(false);
    expect(invoke).not.toHaveBeenCalled();
  });

  it("ignores other keys", () => {
    expect(handlePopupKey({ key: "a", isComposing: false })).toBe(false);
    expect(invoke).not.toHaveBeenCalled();
  });

  it("does not leak an unhandled rejection when the command fails", async () => {
    const consoleError = vi.spyOn(console, "error").mockImplementation(() => {});
    invoke.mockReturnValueOnce(Promise.reject(new Error("denied")));
    expect(handlePopupKey({ key: "Escape", isComposing: false })).toBe(true);
    await Promise.resolve();
    await Promise.resolve();
    expect(consoleError).toHaveBeenCalledOnce();
    consoleError.mockRestore();
  });
});
