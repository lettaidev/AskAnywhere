// Turns a key press in the hotkey recorder into hotkey text for Rust ("Ctrl+Alt+KeyK"; Rust
// checks it and answers with the display form "Ctrl+Alt+K"). Uses `KeyboardEvent.code`
// (physical key), so the keyboard layout does not change the hotkey.

export type Recorded =
  /** Only modifiers so far: keep listening. */
  | { kind: "waiting" }
  | { kind: "cancel" }
  | { kind: "hotkey"; text: string }
  /** No Ctrl or Alt: a plain key as hotkey would get in the way of typing. */
  | { kind: "needsCtrlOrAlt" };

type KeyPress = Pick<KeyboardEvent, "code" | "key" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">;

const MODIFIER_CODES = /^(Control|Alt|Shift|Meta|OS)(Left|Right)?$/;

export function recordHotkey(event: KeyPress): Recorded {
  const plain = !event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey;
  if (event.key === "Escape" && plain) return { kind: "cancel" };
  if (MODIFIER_CODES.test(event.code) || event.code === "") return { kind: "waiting" };
  if (!event.ctrlKey && !event.altKey) return { kind: "needsCtrlOrAlt" };
  const parts = [
    event.ctrlKey && "Ctrl",
    event.altKey && "Alt",
    event.shiftKey && "Shift",
    event.metaKey && "Win",
  ].filter((part): part is string => !!part);
  return { kind: "hotkey", text: [...parts, event.code].join("+") };
}
