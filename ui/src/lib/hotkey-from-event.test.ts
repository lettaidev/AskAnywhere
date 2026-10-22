import { describe, expect, it } from "vitest";
import { recordHotkey } from "./hotkey-from-event";

const press = (code: string, mods: Partial<Record<"ctrl" | "alt" | "shift" | "meta", boolean>> = {}, key = "") => ({
  code,
  key,
  ctrlKey: !!mods.ctrl,
  altKey: !!mods.alt,
  shiftKey: !!mods.shift,
  metaKey: !!mods.meta,
});

describe("recordHotkey", () => {
  it("records the physical key with modifiers in a fixed order", () => {
    expect(recordHotkey(press("KeyK", { alt: true, ctrl: true }))).toEqual({
      kind: "hotkey",
      text: "Ctrl+Alt+KeyK",
    });
    expect(recordHotkey(press("F5", { ctrl: true, shift: true, meta: true }))).toEqual({
      kind: "hotkey",
      text: "Ctrl+Shift+Win+F5",
    });
  });

  it("waits while only modifiers are down", () => {
    expect(recordHotkey(press("ControlLeft", { ctrl: true }))).toEqual({ kind: "waiting" });
    expect(recordHotkey(press("AltRight", { ctrl: true, alt: true }))).toEqual({ kind: "waiting" });
  });

  it("needs Ctrl or Alt", () => {
    expect(recordHotkey(press("KeyK"))).toEqual({ kind: "needsCtrlOrAlt" });
    expect(recordHotkey(press("KeyK", { shift: true, meta: true }))).toEqual({ kind: "needsCtrlOrAlt" });
  });

  it("plain Escape cancels, Ctrl+Alt+Escape is a hotkey", () => {
    expect(recordHotkey(press("Escape", {}, "Escape"))).toEqual({ kind: "cancel" });
    expect(recordHotkey(press("Escape", { ctrl: true, alt: true }, "Escape"))).toEqual({
      kind: "hotkey",
      text: "Ctrl+Alt+Escape",
    });
  });
});
