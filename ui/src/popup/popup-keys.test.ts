import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { handlePopupKey } from "./popup-keys";

describe("handlePopupKey", () => {
  beforeEach(() => invoke.mockClear());

  it("dismisses the popup on Escape via the popup_dismiss command", () => {
    expect(handlePopupKey({ key: "Escape" })).toBe(true);
    expect(invoke).toHaveBeenCalledExactlyOnceWith("popup_dismiss");
  });

  it("dismisses on Escape even while an IME is composing", () => {
    const event = { key: "Escape", isComposing: true };
    expect(handlePopupKey(event)).toBe(true);
    expect(invoke).toHaveBeenCalledExactlyOnceWith("popup_dismiss");
  });

  it("ignores other keys", () => {
    expect(handlePopupKey({ key: "a" })).toBe(false);
    expect(invoke).not.toHaveBeenCalled();
  });

  it("does not leak an unhandled rejection when the command fails", async () => {
    const consoleError = vi.spyOn(console, "error").mockImplementation(() => {});
    invoke.mockReturnValueOnce(Promise.reject(new Error("denied")));
    expect(handlePopupKey({ key: "Escape" })).toBe(true);
    await Promise.resolve();
    await Promise.resolve();
    expect(consoleError).toHaveBeenCalledOnce();
    consoleError.mockRestore();
  });
});
