# Phase 6 — context and per-app rules test report

Date: 2026-10-22 · Build: working tree on `main` after `bd87476` (phase 6 uncommitted)

## Automated

| Gate | Result |
|---|---|
| `cargo fmt --all --check` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace` | PASS — core 114, app shell 53, platform 14 (after review fixes and consent removal) |
| `pnpm -C ui check` (fail on warnings) | PASS — 0 errors / 0 warnings |
| `pnpm -C ui test` | PASS — 32 tests |
| `pnpm -C ui build` | PASS |
| `pnpm tauri build` (unsigned NSIS) | PASS — `AskAnywhere_0.1.0_x64-setup.exe` 2.37 MiB (exe 8.95 MB), before consent removal |

New tests:
- `app_rule_resolver` (+3): Office pastes rich, Outlook pins Draft reply, VS Code pins
  Explain/Fix; user changes win field by field (unchanged fields stay preset, emptied pin list
  hides preset pins, unknown app blockable); console windows stay terminals whatever the
  user's rule says.
- `app_rule_settings` (5): stored by lowercase exe, empty change removes; exe name / pin
  checks (path, no `.exe`, control chars, unknown command, > 9 pins, repeats dropped); 200-app
  cap; only differences from the preset are stored; stored entries cleaned on load.
- `markdown_to_sanitized_html` (5): allowlisted structure; code escaped; typed HTML
  (`<img onerror>`, hidden `<span>`, HTML block) stays visible text; images dropped with alt
  text; links only if the user wrote the exact URL, never `javascript:`, quotes escaped.
- `command_catalog` (+2): command hotkeys unique (case-insensitive), only for commands that
  are on, cleared by Restore for built-ins; an imported hotkey already in use is dropped,
  not the command.
- `settings_import_export` (+1): app rules and UIA-only import (bad exe names dropped).
- `prompt_builder`: "The user is working in the app …" with the friendly name only.
- Platform: friendly name from version info (notepad) and fallback; exe stem; running-app
  list unique `.exe` entries.
- `session_store` (+6): embedded object refuses Replace (view `replaceBlocked`, Enter →
  Copy), Insert/Copy allowed; Excel ready mode refuses multi-line/tab Replace and Insert
  below, single line OK, no paragraph mark in a cell, edit mode inserts; paragraph mark kept
  (Word), not in chat apps; rich HTML for generated answers in Outlook only (foreign link,
  `<img>` never in it; rewrites and Notepad plain); prompt uses friendly name, none when
  sharing is off; pinned commands in view and after a restored result.
- `hotkey_manager` (+2): command hotkeys registered/kept/released by diff, one owned by
  another app inactive, never equal to the main hotkey; set while paused only remembered.
- ACL: new settings commands settings-only.
- UI: `pinnedFirst` keeps global numbers, skips unknown/repeated pins.

Review fixes (see review report disposition): Excel unknown cell state = selected cell;
guards on the full selection; import cannot unblock / un-terminal / switch UIA-only off;
terminal presets stay terminals; one-paragraph rich Replace pasted inline; formula-looking
answers refused in a selected cell; command hotkeys normalized on import; pin lists cleaned.

Revised decision (2026-10-23): clipboard-history consent removed — no popup question, no
Privacy "Ask me again", no `clipboard_history_ack`, no registry read. UIA first, Ctrl+C
fallback with the existing snapshot/restore safeguards; "UI Automation only" stays opt-in.

## GUI manual round (user) — PASS 2026-10-23 (user: all checks)

`pnpm tauri dev` (inside VS 2022 vcvars64) or a release build.

| # | Check | Result |
|---|---|---|
| 1 | Outlook (classic and new): popup lists "Draft email reply" first (with its own Alt number); reply pasted keeps bold/lists | PASS |
| 2 | Outlook: ask for an answer containing an image / a link not in the mail → pasted text has no image, link is plain text | PASS |
| 3 | Word: select a paragraph incl. its mark → Fix grammar → Replace → next paragraph not joined | PASS |
| 4 | Word: selection with a picture → Replace disabled with notice; Insert below works | PASS |
| 5 | Excel ready mode (cell selected): multi-line answer → Replace disabled + notice, Insert below disabled; single-line answer replaces the cell | PASS |
| 6 | Excel edit mode (F2): Replace and Insert below stay in the cell | PASS |
| 7 | Zalo / Telegram: Insert below never sends | PASS |
| 8 | Command hotkey: give Translate Ctrl+Alt+T → select text, press → streams at once, Enter pastes; in KeePass nothing happens; a hotkey owned by another app → "already used" | PASS |
| 9 | Clipboard history on (Win+V): Chrome selection → read at once, no question or notice, the user's clipboard restored afterwards; Privacy → "UI Automation only" → Chrome gives no selection | PASS |
| 10 | Apps tab: add Zalo from the running-app picker, block it → hotkey shows "never reads"; Back to built-in rule | PASS |
| 11 | Pin Translate for Notepad → listed first in Notepad only, number unchanged | PASS |
| 12 | Privacy: share app name off → (log/test) no app name; on → "Microsoft Word" style name | PASS |
| 13 | Elevated Notepad → notice, no keystrokes (regression) | PASS |
| 14 | Word: replace a few words inside a paragraph in Word / Outlook with a formatted answer → no new paragraph | PASS |
| 15 | Word picture selection via the clipboard path (UIA cool-down) → is the picture still detected? | PASS |

## Phase 6 success criteria

| Criterion | Status |
|---|---|
| Outlook: Draft reply first; reply keeps bold/lists; injected `<img>`/foreign links never reach Outlook | unit tests PASS (pins, sanitizer, rich only for generated answers); GUI PASS |
| Zalo/Telegram Insert never sends; Excel edit mode stays in cell; ready mode never overwrites neighbours | unit tests PASS (ready-mode refusals); GUI PASS |
| Word selection with embedded object → Replace refused with notice | unit test PASS; GUI PASS |
| Per-command Translate hotkey streams immediately; paused app ignores it | registration/pause unit tests PASS; GUI PASS (no pause UI before the tray) |
| Elevated Notepad → notice, no keystrokes | unchanged path (capture + paste refuse elevated); GUI regression check pending |
| Prompt contains friendly name only (test) | PASS |

## Unresolved questions
- Excel ready-mode detection relies on UI Automation reporting the focused cell as a data
  item and the edited cell as something else; needs confirming on the user's Excel build
  (checks 5, 6). If UIA does not answer, Excel is treated as a selected cell (safe side).
- Does Word's plain clipboard text carry U+FFFC for pictures (check 15)? If not, the object
  guard works only when UI Automation read the selection.
