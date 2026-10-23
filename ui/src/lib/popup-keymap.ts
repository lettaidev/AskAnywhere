import type { SessionState } from "./ipc";

// Popup keymap (keyboard-only flow). Pure: maps a key + popup context to an action.
//
// | Key                          | Ready           | Streaming | Done / Failed / Stopped          |
// |------------------------------|-----------------|-----------|----------------------------------|
// | Alt+1..9 (digits: list only) | run command N   | —         | run command N (a new answer)     |
// | Enter                        | send prompt     | —         | follow-up if typed, else default |
// |                              |                 |           | (Failed: Retry, never a paste)   |
// | Ctrl+Enter                   | —               | —         | Insert below                     |
// | Ctrl+Shift+C                 | —               | —         | Copy                             |
// | Ctrl+R                       | —               | —         | Regenerate / Retry               |
// | Ctrl+,                       | settings        | —         | settings                         |
// | Esc                          | close           | Stop      | close                            |
//
// Plain digits run commands only while the command list has focus, so typing "5 ideas"
// into the prompt never runs command 5. Shift+Enter is a new line in the prompt. A failed
// answer may be cut off, so Enter retries instead of pasting it over the user's text.

export type KeyAction =
  | { kind: "command"; index: number }
  | { kind: "sendPrompt" }
  | { kind: "followUp" }
  | { kind: "applyDefault" }
  | { kind: "insertBelow" }
  | { kind: "copy" }
  | { kind: "regenerate" }
  | { kind: "stop" }
  | { kind: "settings" }
  | { kind: "close" };

export interface KeyContext {
  state: SessionState;
  /** The prompt input holds text (not just spaces). */
  hasInput: boolean;
  /** Keyboard focus is inside the command list. */
  inCommandList: boolean;
  /** Keyboard focus is on a button or link: Enter/Space activate it natively. */
  onButton: boolean;
}

type Key = Pick<
  KeyboardEvent,
  "key" | "code" | "altKey" | "ctrlKey" | "shiftKey" | "metaKey" | "isComposing"
>;

const FINISHED: SessionState[] = ["done", "failed", "stopped"];

export function keyAction(event: Key, ctx: KeyContext): KeyAction | null {
  // Esc always acts at once, even mid IME composition (the composition is discarded).
  if (event.key === "Escape") {
    return ctx.state === "streaming" ? { kind: "stop" } : { kind: "close" };
  }
  // Keys during IME composition belong to the IME (Enter commits the word).
  if (event.isComposing || event.metaKey) return null;

  const finished = FINISHED.includes(ctx.state);
  const digit = /^Digit([1-9])$/.exec(event.code);
  if (digit && (ctx.state === "ready" || finished) && !event.ctrlKey && !event.shiftKey) {
    if (event.altKey || ctx.inCommandList) return { kind: "command", index: Number(digit[1]) - 1 };
  }
  if (event.key === "Enter" && !event.altKey && !event.shiftKey && !ctx.onButton) {
    if (event.ctrlKey) return finished ? { kind: "insertBelow" } : null;
    if (ctx.state === "ready") return ctx.hasInput ? { kind: "sendPrompt" } : null;
    if (ctx.hasInput && finished) return { kind: "followUp" };
    if (ctx.state === "failed") return { kind: "regenerate" };
    if (finished) return { kind: "applyDefault" };
    return null;
  }
  if (event.ctrlKey && !event.altKey && !event.shiftKey && event.key === ",") {
    return ctx.state === "ready" || finished ? { kind: "settings" } : null;
  }
  if (finished && event.ctrlKey && !event.altKey) {
    if (event.shiftKey && event.code === "KeyC") return { kind: "copy" };
    if (!event.shiftKey && event.code === "KeyR") return { kind: "regenerate" };
  }
  return null;
}
