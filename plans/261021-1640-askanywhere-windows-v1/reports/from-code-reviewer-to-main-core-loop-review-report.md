# Code review: core loop (uncommitted vs 85a2704)

Reviewer: code-reviewer subagent, 2026-10-22. Static review only (its shell was unusable);
runtime claims checked against vendored crate sources (tauri 2.12.4, tauri-runtime-wry
2.12.2, wry 0.57, hyper-util 0.1.21, reqwest 0.13.5). Saved by main session.

## Findings

### High
- **H1 Popup stuck forever after a capture > 10 s.** Table ignores Hotkey/Close/Blur in
  Capturing/Applying; the hotkey manager reaches the table only in exactly that stuck case,
  and the late result is then dropped → session stays Capturing, nothing closes the popup.
- **H2 Replace corrupts the user's text.** `to_plain_text` dropped Html/InlineHtml and decoded
  entities/escapes: `Dear <Name>,` → `Dear ,`, `List<String>` → `List`, `&amp;` → `&`, user's
  own Markdown stripped in VS Code.
- **H3 Loopback `http://` goes through the system proxy in cleartext.** hyper-util's system
  proxy matcher has no automatic localhost bypass.

### Medium
- **M1** Late `session:chunk` after a stop/done snapshot duplicates text and flips UI to
  streaming (eval vs protocol channel ordering).
- **M2** WebView2 browser accelerators on: Ctrl+R/F5 reload the popup mid-session, Ctrl+P prints.
- **M3** Insert below with empty selection sends Right first (moves the caret).
- **M4** Enter on a Failed answer replaces the selection with the partial answer.
- **M5** Corrupt/newer settings file: no reset path → provider setup blocked.
- **M6** Paste failing after the popup hid loses the (paid) answer.
- **M7** VS Code copies the whole line for an empty selection → captured as Selected → Replace
  duplicates the line.

### Low
First-token timeout ignores reasoning chunks; no timeout on error body; stream end without
`[DONE]` counted as success; `write_bytes` on a possibly-null credential blob; Alt+F4 without a
session closes the only window; blur-close restores focus to the target; raw English error
strings shown in the vi UI; prompt cleared even when refused; "saved key kept" placeholder
shown for a different origin; temporary `provider_save` in popup capability (track removal);
failed rebuild quits the app; one IPC event per token; files > 200 LOC (`session_store.rs`
375); Insert below not downgraded after interaction.

### Verified OK (summary)
IPC contract matches (13 commands, args, events, payloads); no lock held while emitting;
stream task lifecycle and stale-run drops; 2b capture/paste touchpoints intact; logging
redaction; key handling (SecretString, local persistence, origin binding, write-only);
DOMPurify allowlist + confirmed links; keymap ("5 ideas" never runs a command, IME ok);
settings durability; crash-recovery mechanics; ffi_guard on all callbacks.

## Disposition (main session, 2026-10-22)

| # | Decision | Change |
|---|---|---|
| H1 | Fixed | `PressAction::ForceClose` when a stuck run is given up while the popup is open → unconditional hide; test `stuck_capture_with_open_popup_forces_close` |
| H2 | Fixed (user chose "split by command") | Rewrite commands (default Replace) paste `as_written` (trim, unwrap a lone code fence); generated answers `to_plain_text` with HTML-looking text kept literally; tests |
| H3 | Fixed | Second HTTP client with `no_proxy()` for loopback base URLs (`AppServices::http(loopback)`) |
| M1 | Fixed | UI drops pieces of runs ≤ last ended run; refresh sequence counter; vitest `popup-session.test.ts` |
| M2 | Fixed | `SetAreBrowserAcceleratorKeysEnabled(false)` + zoom control off in `popup_window::init` (startup and rebuild) |
| M3 | Fixed | Empty capture: Insert below pastes at the caret (Replace mode) |
| M4 | Fixed | Failed answer: default action Copy (buttons still paste on click) |
| M5 | Fixed | `settings_reset` command + two-step "Reset settings" in the setup form |
| M6 | Fixed (user chose "re-show now") | New `PasteOutcome::FocusMovedAfterSend`; outcomes where nothing was sent re-open the popup with the result + notice (`paste_retry.rs`, `SessionStore::restore_result`) |
| M7 | Fixed (needs manual check) | Capture reads `vscode-editor-data` / Chromium custom data; `"isFromEmptySelection":true` (UTF-8 or UTF-16) → Empty |
| Low: reasoning first token | Fixed | Any stream event (incl. reasoning) ends the first-token wait |
| Low: error body | Fixed | 5 s limit |
| Low: no `[DONE]` | Fixed | Body end without `[DONE]` or `finish_reason` → `Stream` error; tests |
| Low: credential null blob | Fixed | zeroing inside non-null branch |
| Low: Alt+F4 | Fixed | `prevent_close` always; hide when no session |
| Low: blur focus | Fixed | Blur close does not restore focus to the target |
| Low: English errors | Fixed | Rust returns codes; UI `refused.*` keys (vi/en) |
| Low: prompt cleared | Fixed | Cleared only when the request started |
| Low: key placeholder | Fixed | Shown only while the URL equals the saved one |
| Low: provider_save in popup | Accepted | Temporary; removed when the settings window's provider form exists |
| Low: failed rebuild quits | Accepted | Logged; WebView2 browser loss is rare; revisit in hardening |
| Low: one event per token | Deferred | Measure first (plan risk: one 60 ms UI throttle) |
| Low: file sizes | Fixed | `session_store.rs` split into `session_store/{runs,apply}.rs` |
| Low: Insert below after interaction | Accepted | Not destructive (no overwrite) |

Also fixed (main session): `cmd.exe` / `powershell.exe` / `pwsh.exe` removed from terminal
presets (console windows are caught by window class; GUI windows of those processes, e.g. the
delayed-paste test target, were wrongly Copy-only); tokio 1.54.0 (yanked) → 1.54.1.

Reviewer questions answered: (1) both recovery paths were exercised manually (renderer kill →
reload, browser kill → rebuild, app alive); (2) every former skip-list entry is in `PRESETS`;
(3) downgraded Replace → Copy overwrites the clipboard as a normal user copy: plan-sanctioned,
kept; (4) H2/M4 decided above.

## Unresolved questions
- M7 marker location in VS Code's clipboard data is unverified at runtime (manual round).
