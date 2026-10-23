---
title: Five default commands with design icons
status: in-review
created: 2026-10-23
---

# Five default commands

Built-ins become Ask · Explain · Summarize · Translate · Rewrite (this order), each with the
Lucide icon of the `context.html` chip row. Users add more as custom commands.

## Decisions (user)
- Ask = normal command: answers the question/request in the selection (View; Enter copies).
  Text-is-data rule stays: instruction tells the model to answer, never obey the text.
- Removed built-ins (fix-grammar, improve-writing, make-shorter, more-professional,
  more-friendly, draft-reply) are dropped from saved settings (app unreleased).

## Design
- Ids kept: `explain`, `summarize`, `translate` (user edits survive). New: `ask`, `rewrite`
  (Improve writing's instruction, Replace).
- `builtin_commands::Command` gets `icon` (Lucide name); built-in emoji empty. Catalog/IPC
  views carry `icon`; UI draws the emoji when set (custom, or user-set on a built-in), else
  the icon. Icons: messageCircleQuestion, zap, fileOutput, languages, pencil.
- Translate name shortened ("Translate"/"Dịch"); VI↔EN default unchanged.
- Presets: email apps pin `rewrite`; code editors pin `explain`.

## Touchpoints
Core: `builtin_commands.rs`, `command_catalog.rs`, `app_rules/builtin_app_presets.rs` + tests
using old ids. Shell: `ipc/session_commands.rs`, `ipc/settings_commands.rs`,
`ipc/history_commands.rs`, tests. UI: `lib/icon.svelte`, `lib/ipc.ts`, `lib/settings-client.ts`,
`history/history-client.ts`, popup `command-list.svelte`, settings `commands-tab.svelte`,
`app-rule-editor.svelte`, `command-editor.svelte`, `history-entry.svelte`. Docs mentioning
the 9 built-ins.

## Acceptance
- Fresh settings: exactly 5 commands, order above, Alt+1..5, icons as in design (popup,
  Settings list, app-rule pins, History).
- Custom commands: add/edit/delete/reorder/hotkeys/import/export unchanged; emoji shown.
- Built-in edit/off/restore work; restore gives the 5.
- Gates: fmt, clippy, all tests, svelte-check, vitest, build; real popup shows the 5 chips.

## Result
Done, all gates green; release build verified: 5 chips with icons, Settings list, Ask on a
question and on a request, Rewrite fixes + replaces in Notepad (clipboard kept). Review:
`../reports/code-review-261023-2319-five-default-commands-report.md` (no Critical/High).
Rewrite also fixes spelling/grammar (Fix spelling is gone). Open: older saved lists put
Ask/Rewrite last (Restore built-in commands fixes it).
