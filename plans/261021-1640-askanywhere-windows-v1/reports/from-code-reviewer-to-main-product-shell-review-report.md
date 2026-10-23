# Product shell review (tray, pause, Quit, history, onboarding, About)

Date: 2026-10-23 · Reviewer: code-reviewer · Scope: uncommitted working tree (git diff + untracked)

## Method / limits
- Bash tool broken in this subagent (profile parse error `-c: line 186: unexpected EOF`), same as earlier
  reviews. Static review only: Read/Grep plus vendored sources (tauri 2.12.4, windows 0.62.2, windows-core
  0.62.2). **NOT run: cargo fmt/clippy/test, svelte-check, vitest, vite build.** `git diff` unavailable, so
  modified files were reviewed whole.

## Overall
Solid. Thread rules (no webview build on main thread, `changing` lock never taken on main thread, tray refresh
never under a lock) hold. Capabilities and ACL tests match the acceptance criteria. No Critical or High
findings. Main risks: history performance on large files, a narrow "written while off" race, and misleading
"hotkey inactive" text while paused.

## Critical
None.

## High
None.

## Medium

**M1. History reads decrypt the whole file on every list/search keystroke and for single-entry ops**
- `src-tauri/src/ipc/history_commands.rs:62-69` (`find`), `:98-112`; `crates/askanywhere-core/src/history/history_store.rs:168-177`.
- `history_entry`, `history_copy` call `entries()`: they read the full file, DPAPI-decrypt and JSON-parse up to
  1 100 entries just to find one id, even though the id is stored in clear text. `history_list` does the same
  on every debounced keystroke (200 ms). With the default 20 000-char limit (max 100 000) and 1 000 entries,
  the file is tens of MB (up to ~300 MB at max). Each search then means seconds of CPU and a large temporary
  allocation, running on a tokio worker (`command(async)` does not use spawn_blocking), the same runtime
  that streams answers. The plan's risk note ("list view loads previews only") is met only at the IPC
  boundary, not in the backend.
- Fix: add `HistoryStore::entry(id)` that scans `raw_lines()` by `line_id` and decrypts only the match. Use it
  in `find`. For the list: cache decrypted entries behind the store mutex (invalidate on append/delete/clear),
  or run the command body in `spawn_blocking`. At minimum, wrap the list body in
  `tauri::async_runtime::spawn_blocking`.

**M2. An answer can still be written right after history is turned off and cleared**
- `src-tauri/src/answer_history.rs:27-50`.
- `history_enabled()` is checked before `spawn_blocking`, and `append` does not check it again. Sequence: an
  answer finishes → the task is queued → the user unticks History and clicks Delete in Privacy → `clear()`
  runs → the queued `append` recreates `history.jsonl` with the new entry while history is off. The window
  is small but real (streams end at any moment). This breaks "nothing written while off" and "Clear removes
  file".
- Fix: check `services.history_enabled()` again inside the blocking task, right before `append`. To close
  the race fully, have `clear` and the disable path take the store mutex. For example, give
  `HistoryStore::append_if(|| enabled(), &entry)` the check under `lines.lock()`.

**M3. While paused, Settings says another app owns the hotkey**
- `src-tauri/src/ipc/settings_commands.rs:115` (`hotkey_active: hotkeys.is_registered()`), `ui/src/settings/general-tab.svelte:70`,
  `en.json "general.hotkeyInactive"`. Command hotkeys get the same "inactive" mark in `commands-tab.svelte:117`.
- Pausing from the tray clears `registered`. General then shows the error "another app may be using it.
  Choose another one." This pushes users to change a hotkey that works.
- Fix: add `paused: bool` to `GeneralView` (and to `CommandsView`). Show a "Hotkeys are paused, resume from
  the tray" hint instead of the error.

**M4. The About and onboarding privacy text overstates what leaves the PC**
- `ui/src/lib/i18n/en.json:292` ("Only the text you select (and your question) goes to the AI provider") and the vi
  equivalent; also `onboarding.welcomePrivacy`.
- `share_app_name` defaults to true (`settings_schema.rs:80`), so the friendly app name is sent too, along with
  the AI rules. This is a user-facing privacy statement, so it must be exact.
- Fix: "The text you select, your question and (unless turned off in Privacy) the app's name…".

## Low

**L1. The onboarding window can close any window.** `src-tauri/capabilities/onboarding.json:14`
`core:window:allow-close`. Verified in tauri 2.12.4 `window/plugin.rs:13-21`: window commands take an optional
`label` and act on that window. A compromised onboarding page could close Settings or History, or turn the
popup's close into `close_session`. The impact is low, but this goes beyond "close itself". Fix: a tiny
`onboarding_close` app command that takes `WebviewWindow` and closes only the window whose label is
`onboarding` (the same pattern as `close_popup`), or accept the risk and document it.

**L2. `open_link` from onboarding accepts any http(s) URL.** `src-tauri/src/lib.rs:69-83`. The guide only needs
the Gemini key page. Fix (optional): if `webview.label() == ONBOARDING_LABEL`, allow only
`aistudio.google.com`. Also, `refusalText` maps `invalidLink`/`browserFailed` to the "settings not saved"
fallback (`provider-step.svelte:34`). Add those error keys.

**L3. A torn append damages the next entry too.** `history_store.rs:150-154`. If the process dies mid-write
(Quit's `app.exit(0)` does not wait for history writes), the file ends without `\n`. The next append is then
glued onto the torn line and both are lost silently. Fix: before appending, if the file is non-empty and its
last byte is not `\n`, write a `\n` first. Alternatively, start each line with `\n` and filter empty lines
(already done).

**L4. `clear()` leaves `history.jsonl.tmp`** (encrypted entries) behind after a crash during compaction or
delete. `history_store.rs:197-206`. Fix: also `remove_file(tmp_path(&self.path))` and ignore NotFound.

**L5. The pause toggle is read-then-set outside the lock.** `tray_menu.rs:166-176`. Two quick clicks start two
threads that both read `paused=false` and both pause, so the Resume click is lost. Quit can also be
followed by a pending resume. Fix: `HotkeyManager::toggle_paused(app) -> bool`, which reads and flips under
`changing`. Make it a no-op once quitting starts (an `AtomicBool quitting`).

**L6. A tray refresh race can leave a stale label or icon.** `tray_menu.rs:92-115`. `settings_admin::applied`
(tokio worker) and the pause thread can refresh at the same time. Each makes several blocking round trips to
the main thread, so the one that read `paused` earlier can finish last: the menu says "Pause" with an
undimmed icon while paused. Fix: serialize `refresh` with a `Mutex<()>` and read `is_paused()` inside it.
Optionally, refresh from `applied` only when the language changed (about 8 main-thread round trips per
settings save today).

**L7. Tray About can open on the wrong tab.** `settings_window.rs:24-31`. If Settings is being created by
another `spawn_open` at the same moment, `existed=false` while `open` returns the existing window, so no
fragment and no event: the About tab is not shown. Rare. Fix: always emit `settings:show-tab` when a window
already existed at `tool_window::open` time (return a created/existed flag from `open`).

**L8. `history_copy` can break a paste in progress.** `history_commands.rs:136-144`: `EmptyClipboard` ends a
payload we are still offering. Very unlikely (needs a click in History during a sub-second paste). Fix: take
`HotkeyManager::begin_work()` around the copy, or refuse with `busy`.

**L9. Follow-ups and regenerates each store the full selection again.** Each one is a new entry that repeats
`input` (up to 100k chars), which inflates file size (see M1). Consider storing `input` only once per
session, or accept this and document it.

**L10. Test gaps vs. plan slice C.** No quit-wait test. No `set_paused` round-trip test (pause → `set_commands`/
`change_main` → resume registers the remembered keys). `set_paused` needs an AppHandle, but the logic could be
split into a closure-injected method like `change_main` so it can be tested.

**L11. DPAPI wipe.** `dpapi.rs:79-82`: the manual zero loop plus `black_box(&data)` can still be optimized
away. `zeroize` is already a dependency of the platform crate: use `data.zeroize()`. The `Stored` plaintext
strings in `encode`/`decode` are also not zeroized (only the JSON buffer is). This is minor because the
plaintext lives in the session anyway.

**L12. Plan/doc drift.** The plan says the history is "Not imported/exported". The export still writes
`history_enabled`/`onboarding_done` (harmless flags, not imported). `ipc/onboarding_commands.rs`,
`welcome-step.svelte` and `hotkey-step.svelte` were not created (inlined, which is fine). Update the plan's
file list.

## Verified OK
- Deadlocks:
  - `set_paused` runs only on the dedicated "pause" and "quit" threads.
  - `change_main`/`set_commands` run only from `command(async)` commands, from `spawn_blocking`
    (`onboarding_window::closed`) or at setup (inline main-thread registration).
  - Nothing takes `changing` on the main thread.
  - `tray_menu::refresh` is never called while `changing` or `commands` is held (`applied` runs after
    `set_commands` returns; `toggle_pause` runs after `set_paused`).
  - No caller of `applied` runs on the main thread. Every `change` caller is async or `spawn_blocking`.
- Mock runtime: `refresh` returns early because `tray_by_id` is None, so the ACL tests never reach
  `ui_language`/Win32 calls.
- Windows are never built on the main thread. Tray, menu, setup and onboarding opens go through `spawn_open`
  (tokio). All new callbacks use `ffi_guard!` (tray menu and click handlers, the quit `run_on_main_thread`
  closure, `with_webview`, `on_window_event`).
- Quit:
  - It pauses hotkeys, closes the session on the main thread, then polls `is_busy` (paste `end_work` runs
    after the restore inside `run`) with a 5 s cap and calls `exit(0)`.
  - `exit(0)` is not blocked: there is no ExitRequested handler.
  - The paste worker sees the session gone and cancels before it touches the clipboard.
- History:
  - Off by default (`settings_schema.rs:83`) and never imported (`merge` leaves the field alone; tested).
  - Uses DPAPI user scope with `CRYPTPROTECT_UI_FORBIDDEN`, entropy and `LocalFree`.
  - Each line is `<id>:<base64>`, so delete and trim never decrypt.
  - Compaction at 1100 → 1000 goes through temp file + durable replace. `clear` removes the file.
    Corrupt or foreign lines are skipped.
  - `HistoryEntry` Debug is redacted. Logs record only `kind` and `paused`; no text is logged.
- ACL:
  - `build.rs` lists all 5 history commands plus `app_info`.
  - settings.json adds only `history_clear` and `app_info`. history.json has no settings, provider or
    session commands. onboarding.json has only provider setup, `settings_general`, `ui_prefs`,
    `open_link` and close.
  - `ipc_acl_tests.rs` covers every one of these grants and denials.
  - No `dialog:`, `autostart:` or `fs:` grants.
- Onboarding:
  - `wanted()` = not done && no providers && writable.
  - Destroyed → `spawn_blocking` sets `onboarding_done`.
  - `try_it_done` emits with a `()` payload, to the onboarding label only, after `Pasted` or a successful
    Copy.
  - `ProviderForm` uses only `provider_test` and `provider_upsert`.
- Tray: the menu items match the spec. Left-click Up opens Settings. Labels come from the UI JSON with
  English fallback. The icon is dimmed and the tooltip changes while paused. `applied` rebuilds the menu on
  a language change.
- Contracts: the new `Settings` fields have serde defaults (forward and backward compatible). `PrivacyView`
  and `SettingChange` changes are additive. UI types in `settings-client.ts` match.
- XSS: history text is rendered through Svelte text interpolation only.

## Unresolved questions
1. Is it intended that closing the guide by quitting from the tray, or by a Windows logoff, during first run
   counts as "done", so the guide never opens again?
2. Should pausing also hide the popup or cancel a running stream, or only stop hotkeys (current behaviour)?
3. Is it acceptable that `history_list` runs on the async runtime, or should all history I/O go through
   `spawn_blocking`? This affects how M1 is fixed.
4. Should `Language = System` in the tray follow the same source as the webview (`navigator.language`)
   rather than `GetUserDefaultUILanguage`? They can differ on mixed-locale installs.

## Disposition (main, 2026-10-23)

Gates re-run after fixes (reviewer's shell failed): fmt, clippy -D warnings, cargo test (core 122,
app shell 59, platform 15), svelte-check 0/0, vitest 32, vite build — all PASS.

| # | Action |
|---|---|
| M1 | Fixed: `HistoryStore::entry(id)` decrypts only the matching line (entry/copy); `history_list` runs on the blocking pool |
| M2 | Fixed: `append_if` asks "still enabled?" under the store lock at write time; test (no file after clear + refused late write) |
| M3 | Fixed: `paused` in `GeneralView` and `CommandsView`; General shows "paused, resume from the tray", command hotkey tooltip likewise |
| M4 | Fixed: About and guide texts name the app name and AI rules |
| L1 | Fixed: `core:window:allow-close` removed; `close_onboarding` command closes only the guide; ACL test (`plugin:window\|close` denied for the guide) |
| L2 | Fixed: guide may open only `aistudio.google.com`; link failure shows the URL to visit |
| L3 | Fixed: first append of a run ends a torn last line first; test |
| L4 | Fixed: `clear` also removes `history.jsonl.tmp`; test |
| L5 | Fixed: `toggle_paused` reads and flips under `changing` |
| L6 | Accepted: a stale label/icon after a pause racing a settings save is cosmetic and corrected by the next refresh |
| L7 | Accepted: needs a tray About during window creation; tab can be picked by hand |
| L8 | Fixed: `history_copy` refused (`busy`) while a capture or paste holds the work token |
| L9 | Accepted: entries keep the full selection each (simple, self-contained) |
| L10 | Accepted: quit wait relies on the busy token (unit-tested); pause → edit already tested; GUI checks 5–6 |
| L11 | Fixed: DPAPI plain-text buffer wiped with `zeroize` |
| L12 | Plan file list already updated; exported flags are ignored on import (tested) |

Questions: 1 yes (any close = done, as decided); 2 hotkeys only (unchanged); 3 list on the
blocking pool, single-entry reads are one line; 4 kept (tray falls back to the Windows display
language only for "System"; noted for the GUI round).
