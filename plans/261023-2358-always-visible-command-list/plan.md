---
title: Command list always visible in the popup
status: in-review
created: 2026-10-23
---

# Command list always visible

Today the chip row shows only in `ready`; after a command or Enter it disappears. Keep it
for the whole popup session.

## Behavior
- Shown whenever the session is unlocked: ready, streaming, applying, done, failed, stopped.
- Streaming / applying: chips visible but disabled (Rust refuses a run with `busy`; Esc
  stops first).
- Done / failed / stopped: a chip, Alt+1..9 (or a digit with the list focused) runs that
  command on the same selection as a new answer (backend already allows `Run` from these
  states; it replaces the answer and the follow-up thread).
- No selection: list disabled with the existing "select text" hint, as in ready.
- Other keys, footer, follow-up and result actions unchanged.

## Touchpoints
`ui/src/popup/popup-app.svelte` (gate), `ui/src/popup/command-list.svelte` (`busy` prop),
`ui/src/lib/popup-keymap.ts` (+ table comment) and its test. No Rust / IPC change.

## Acceptance
- Real app: chips visible while streaming (disabled), after done, after a typed prompt
  answer, after a follow-up; picking another command after an answer gives a new answer.
- Gates: svelte-check, vitest, release build; Rust untouched.

## Result
Done, gates green (svelte-check 0/0, vitest 33/33, release build). Real app (dev instance):
chips visible in ready, disabled while streaming, enabled after a command, a 2nd command, a
follow-up, a typed prompt; Alt+3 / mouse click after an answer start a new run; after a
click, focus returns to the prompt and Enter applies (copied), no re-run. No selection:
chips disabled + hint. Review: `../reports/code-review-261024-0010-always-visible-command-list-report.md`
(no Critical/High). Open: typed prompt text stays when a command runs after an answer.
