import { describe, expect, it } from "vitest";
import { type KeyContext, keyAction } from "./popup-keymap";

const key = (k: string, code: string, mods: Partial<KeyboardEvent> = {}) => ({
  key: k,
  code,
  altKey: false,
  ctrlKey: false,
  shiftKey: false,
  metaKey: false,
  isComposing: false,
  ...mods,
});
const ready: KeyContext = {
  state: "ready",
  hasInput: false,
  inCommandList: false,
  onButton: false,
};
const done: KeyContext = { ...ready, state: "done" };

describe("keyAction", () => {
  it("Alt+digit runs a command; plain digits only in the command list", () => {
    expect(keyAction(key("5", "Digit5", { altKey: true }), ready)).toEqual({
      kind: "command",
      index: 4,
    });
    expect(keyAction(key("5", "Digit5"), { ...ready, hasInput: true })).toBeNull();
    expect(keyAction(key("5", "Digit5"), ready)).toBeNull();
    expect(keyAction(key("5", "Digit5"), { ...ready, inCommandList: true })).toEqual({
      kind: "command",
      index: 4,
    });
    expect(keyAction(key("0", "Digit0", { altKey: true }), ready)).toBeNull();
  });

  it("commands run again once an answer is over, never while it streams", () => {
    const alt1 = key("1", "Digit1", { altKey: true });
    for (const state of ["done", "failed", "stopped"] as const) {
      expect(keyAction(alt1, { ...done, state })).toEqual({ kind: "command", index: 0 });
    }
    expect(keyAction(key("2", "Digit2"), { ...done, inCommandList: true })).toEqual({
      kind: "command",
      index: 1,
    });
    // Digits typed into a follow-up stay text; Alt+digit still picks a command.
    expect(keyAction(key("2", "Digit2"), { ...done, hasInput: true })).toBeNull();
    expect(keyAction(alt1, { ...done, hasInput: true })).toEqual({ kind: "command", index: 0 });
    expect(keyAction(alt1, { ...done, state: "streaming" })).toBeNull();
    expect(keyAction(alt1, { ...done, state: "applying" })).toBeNull();
  });

  it("Enter sends, follows up or applies the default", () => {
    expect(keyAction(key("Enter", "Enter"), { ...ready, hasInput: true })).toEqual({
      kind: "sendPrompt",
    });
    expect(keyAction(key("Enter", "Enter"), ready)).toBeNull();
    expect(keyAction(key("Enter", "Enter"), done)).toEqual({ kind: "applyDefault" });
    expect(keyAction(key("Enter", "Enter"), { ...done, hasInput: true })).toEqual({
      kind: "followUp",
    });
    expect(keyAction(key("Enter", "Enter", { shiftKey: true }), done)).toBeNull();
    expect(keyAction(key("Enter", "Enter"), { ...done, state: "streaming" })).toBeNull();
    // A focused button (e.g. Copy) keeps its own Enter.
    expect(keyAction(key("Enter", "Enter"), { ...done, onButton: true })).toBeNull();
  });

  it("result shortcuts only on a finished answer", () => {
    expect(keyAction(key("Enter", "Enter", { ctrlKey: true }), done)).toEqual({
      kind: "insertBelow",
    });
    expect(keyAction(key("C", "KeyC", { ctrlKey: true, shiftKey: true }), done)).toEqual({
      kind: "copy",
    });
    expect(keyAction(key("r", "KeyR", { ctrlKey: true }), { ...done, state: "stopped" })).toEqual(
      { kind: "regenerate" },
    );
    expect(keyAction(key("r", "KeyR", { ctrlKey: true }), ready)).toBeNull();
    // Ctrl+C alone stays the normal copy-selected-text key.
    expect(keyAction(key("c", "KeyC", { ctrlKey: true }), done)).toBeNull();
  });

  it("Esc stops while streaming, else closes, even mid composition", () => {
    const streaming = { ...ready, state: "streaming" as const };
    expect(keyAction(key("Escape", "Escape"), streaming)).toEqual({ kind: "stop" });
    expect(keyAction(key("Escape", "Escape", { isComposing: true }), ready)).toEqual({
      kind: "close",
    });
  });

  it("IME composition keys are left alone", () => {
    const composing = key("Enter", "Enter", { isComposing: true });
    expect(keyAction(composing, { ...ready, hasInput: true })).toBeNull();
  });

  it("retries a failed answer on Enter instead of pasting it", () => {
    const failed = { state: "failed" as const, hasInput: false, inCommandList: false, onButton: false };
    expect(keyAction(key("Enter", "Enter"), failed)).toEqual({ kind: "regenerate" });
    expect(keyAction(key("Enter", "Enter"), { ...failed, hasInput: true })).toEqual({ kind: "followUp" });
  });

  it("opens settings with Ctrl+, except while busy", () => {
    const ctrlComma = { ...key(",", "Comma"), ctrlKey: true };
    const ready = { state: "ready" as const, hasInput: false, inCommandList: false, onButton: false };
    expect(keyAction(ctrlComma, ready)).toEqual({ kind: "settings" });
    expect(keyAction(ctrlComma, { ...ready, state: "streaming" })).toBeNull();
  });
});
