# Phase 7 — product shell test report

Date: 2026-10-23 · Build: working tree on `main` after `c80d10a` (phase 7 uncommitted)

## Automated

| Gate | Result |
|---|---|
| `cargo fmt --all --check` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace` | PASS — core 122, app shell 59, platform 15 (after review fixes) |
| `pnpm -C ui check` (fail on warnings) | PASS — 0 errors / 0 warnings |
| `pnpm -C ui test` | PASS — 32 tests |
| `pnpm -C ui build` | PASS (4 pages: popup, settings, history, onboarding) |
| `pnpm tauri build` (unsigned NSIS) | PASS ? `AskAnywhere_0.1.0_x64-setup.exe` 2.47 MiB (exe 9.84 MB) |

New tests:
- `history_store` (8): newest first, file never holds plain text; search case-insensitive
  over app/command/prompt/input/answer; delete one / clear removes the file / append after
  clear; trim to newest 1 000 at 1 100 lines via temp file, reopened store counts lines;
  torn/garbage lines skipped, another account's file → no entries, no error; Debug hides texts;
  one entry by id; late write refused after clear (no file); entry after a torn line kept;
  clear removes the temp file.
- `dpapi` (1): round trip; plain text not in the blob; garbage and tampered blobs refused.
- `settings_import_export`: a file never turns history on or marks the guide done.
- `tray_menu` (2): labels from the UI dictionaries (vi differs, missing key → key); paused
  icon grey + half alpha.
- `hotkey_manager` (+1): busy while a capture or paste holds the token.
- `session_store` (+1): history entry = app name, command, selection, answer; follow-up
  question kept, Regenerate keeps it, command kept; closed session → none.
- ACL (+2, 1 extended): history commands history-window only (`history_clear` also
  settings); guide may only set up a provider, read the hotkey, open a link, close itself
  (`close_onboarding`, never `plugin:window|close`); `open_link` popup + guide only;
  `ui_prefs` for all four windows; new capability files grant no Rust-only plugins.

Review fixes (see review report disposition): single-line history reads, list on the
blocking pool; no history write after it was turned off; "paused" instead of "hotkey used by
another app"; privacy texts name the app name and AI rules; guide closes only itself and opens
only the Gemini key page; torn line repair; temp file cleared; pause toggle atomic; copy from
history refused during a paste; zeroize.

## GUI manual round (user) — PASS 2026-10-23 (all 13 checks)

`pnpm tauri dev` (inside VS 2022 vcvars64) or a release build.

| # | Check | Result |
|---|---|---|
| 1 | Fresh profile (no settings): guide opens at start; Back/Next; provider form saves + Test connection; "get a free Gemini key" opens the browser | PASS |
| 2 | Guide try-it: Notepad, select, hotkey, Fix spelling & grammar, Enter → step shows "It worked!"; Finish closes; restart → no guide | PASS |
| 3 | Close the guide at step 1 → restart → no guide; Settings → AI still works | PASS |
| 4 | Tray icon present; left-click opens Settings; right-click menu in vi and en (switch language in General → menu follows) | PASS |
| 5 | Pause → icon grey, tooltip "paused", main + command hotkeys do nothing (another app can take Ctrl+Alt+Space); Settings → General says "paused" (not "used by another app"); change hotkey while paused → still paused; Resume → both work | PASS |
| 6 | Quit during a paste (long answer into Notepad) → paste finishes, clipboard restored, then app exits | PASS |
| 7 | Quit while idle → exits at once; no tray ghost icon | PASS |
| 8 | History off (default): run commands → no `history.jsonl` in `%LOCALAPPDATA%\com.askanywhere.app` | PASS |
| 9 | Privacy → history on: answers saved; tray → History lists newest first; search; Show all; Copy answer → clipboard; Delete one; Delete all | PASS |
| 10 | `history.jsonl` opened in Notepad → no readable text; copy the file to another Windows account → History empty | PASS |
| 11 | Privacy → history off → "Delete all saved answers" offered; confirm → file gone | PASS |
| 12 | Tray → About → Settings opens on About with the version; with Settings already open on another tab → switches to About | PASS |
| 13 | Popup, Settings, History and the guide open together without hangs; closing each frees it (Task Manager) | PASS |

## Phase 7 success criteria

| Criterion | Status |
|---|---|
| Onboarding < 2 min with a key (3 testers); free-tier guidance | GUI PASS (checks 1–3, 1 tester); 3-tester timing with the beta |
| Pause stops all hotkeys incl. per-command; survives edits; tray shows paused | unit tests PASS (pause/change/commands); GUI PASS (5) |
| Quit during a paste waits for the restore | busy-token unit test PASS; GUI PASS (6) |
| History OFF → no file; ON → searchable; unreadable without the user's DPAPI context; Clear deletes the file | unit tests PASS (store, DPAPI); GUI PASS (8–11) |
| Settings window cannot read history; history window cannot change settings | ACL tests PASS |

## Unresolved questions
- Language "System": tray uses the Windows display language, windows use WebView2's
  `navigator.language`; on mixed-locale installs they may differ (check 4).
- Tray icon in the overflow area by default (Windows 11 hides new icons): the guide's done step
  says "near the clock"; should it also say how to pin it?
