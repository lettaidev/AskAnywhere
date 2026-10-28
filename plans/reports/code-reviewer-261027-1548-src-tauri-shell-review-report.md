# src-tauri shell production-readiness review (2026-10-27)

Scope: `src-tauri/**` (~8.3k lines incl. tests), focus HEAD (d1ca702, f99cb30, faa5f6f). Static review only; no cargo/pnpm run.
Deps verified in registry: tauri 2.12.4, tauri-plugin-dialog 2.8.3, tauri-macros 2.7.3.

## Overall
State machine + run-id/session-id filtering are solid: stale pieces dropped (`runs.rs:461-479`), `attach_task` handles
fast-finishing tasks (`runs.rs:432-440`), every hide path clears + cancels (`popup_window.rs:186`, `session_store.rs:143-150`),
the overlay is cancelled with its session, the remembered model is filtered by `saved_pick()` and dropped on provider/model
removal. ACL files match `build.rs` and the real per-window UI usage; `model_pick_save` is the only settings write granted to
popup (narrow, validated, ACL-tested). No runtime `unwrap/expect` in command paths. No Critical/High defects found.

## Medium

M1 [CONFIRMED] Session events with user/AI text are readable by every window. `ipc/session_events.rs:248-296` emits
`session:chunk` (answer text) and `session:error` (`detail` = provider body, may quote user text) with `emit_to(POPUP_LABEL)`.
Tauri delivers `emit_to` events to any JS listener registered with target Any (`tauri-2.12.4/src/event/listener.rs:346-351`),
and settings/history/onboarding all hold `core:event:allow-listen`. Contradicts `docs/code-standards.md` IPC rule ("events
carry ids/state only ... data for one window goes through a command return or `ipc::Channel`") and the file's own
"Sent to the popup only" comment; the settings window's "never sees user or AI text" guarantee is not enforced.
Exploit needs script execution in another window (CSP is strict), so defense-in-depth, not a live leak.
Fix: pass a `tauri::ipc::Channel<StreamEvent>` from the popup in `run_command/send_prompt/follow_up/regenerate`, keep
only ids/run/state on events (`session:done` already fits). Add a test asserting no text-bearing event names.

M2 [CONFIRMED path / PLAUSIBLE stall] `model_pick_save` is a sync command (`ipc/session_commands.rs:186-199`), so it runs on
the main UI thread and does a durable settings write: tmp write + `sync_all`, `.bak` copy, `MoveFileExW(WRITE_THROUGH)`
with up to 9x50 ms sleeps on AV/indexer locks (`settings_store.rs:138-152`, `durable_file_replace.rs:23-44`), and it waits
on the store's `writer` mutex if the settings window is saving. Main thread owns popup, hotkey handling and (when armed)
the WH_KEYBOARD_LL hook, so a slow disk freezes the popup and lags system-wide typing. It touches no Win32 window, so
the "Win32 commands stay sync" rule does not apply. Fix: `#[tauri::command(async)]` (or spawn_blocking).
Related, lower impact: `run_command/send_prompt/...` read Credential Manager (`provider_setup.rs:87`) and `open_link`
calls `ShellExecuteW` without `SEE_MASK_FLAG_NO_UI` (`browser_launcher.rs:15`, may show a modal error box) on the main thread.

M3 [CONFIRMED semantics / PLAUSIBLE impact] `#[tauri::command(async)]` sync fns run inline on a tokio worker (no
spawn_blocking). `settings_export`/`settings_import` call `blocking_save_file`/`blocking_pick_file`
(`ipc/settings_commands.rs:576,596`), which park on `rx.recv()` for as long as the dialog is open
(`tauri-plugin-dialog-2.8.3/src/lib.rs:85-93`). The global runtime is `tokio::Runtime::new()` (workers = cores), and answer
streams, `spawn_open` and update checks share it: on 1-2 vCPU machines/VMs an open file dialog stalls streaming. Also
blocking decrypt/rewrite in `history_entry/history_delete/history_clear` (`ipc/history_commands.rs:130-178`) unlike
`history_list`. Fix: use the callback dialog API + oneshot, or wrap these bodies in `spawn_blocking`.

## Low

L1 [PLAUSIBLE] Paste hide timeout loses the answer silently. `paste_flow.rs:151-166`: after 2 s `recv_timeout` the paste is
cancelled but the posted hide closure stays queued; when the main thread recovers it hides the popup and clears the
session (`popup_window.rs:186`) with no notice, and meanwhile the session sits in `Applying` (hotkey/Esc/blur ignored by
the table). Fix: share an `AtomicBool cancelled` with the closure; on timeout set it and call `refused(app,id,...)`.

L2 [CONFIRMED path] Late capture result leaves the LL keyboard hook installed. `capture_flow.rs:175-179` returns before
`capture_key_guard::disarm()` (`:188`). After a stuck capture + ForceClose (`hotkey_manager.rs:370-373`) no newer run
disarms, so `HOOK` stays set (`capture_key_guard.rs:61-69`): pass-through after 5 s, but every keystroke system-wide still
routes through the main thread until the next text capture (worse combined with M2). Fix: disarm when `busy` is None.

L3 [CONFIRMED race, narrow] `history_copy` checks `is_busy()` then writes the clipboard without claiming a work token
(`ipc/history_commands.rs:147-159`). A paste starting in between (main-thread `begin_work`) can either paste the history
text instead of the answer (write lands between paste's clipboard set and Ctrl+V) or have the user's copy undone by the
paste's clipboard restore. Fix: `begin_work()`/`end_work()` around the copy.

L4 [CONFIRMED] Quit/update stop window is not closed to new work. `stop_work` pauses hotkeys (`app_quit.rs:271-291`) but
the tray "Capture screen area" and popup capture button bypass pause by design (`screen_capture_flow.rs:274-313`), and
`HotkeyManager::reopen` ignores pause (`hotkey_manager.rs:211-214`), so a failed paste re-shows the popup during Quit.
Result: Quit waits the full 5 s or exits with the overlay/popup up; update install reports "busy". Fix: a `quitting` flag
checked by `start_from_tray`, `start_from_popup` and `paste_retry::show`.

L5 [CONFIRMED] `SessionResult` has no `prompt` (`session_store/apply.rs:141-157`, `restore_result` `:223-240`): after a re-shown
failed paste, Regenerate/Follow-up records history with `prompt: None` (`runs.rs:405-423`). Add `prompt` to the struct.

L6 [CONFIRMED] `reset_settings` deletes keys of `settings.get().providers` (`provider_admin.rs:204-221`), but for an
Unreadable file `load` returns `Settings::default()` (`settings_store.rs:156-167`), so no key is removed and the old
providers' API keys stay orphaned in Credential Manager (only uninstall cleanup removes them). The doc comment claims
otherwise. Fix: before reset, best-effort parse `providers[].id/endpoint_url` from the raw file, or `delete_all` by prefix.

L7 [PLAUSIBLE, product] d1ca702 allows query strings in endpoint URLs (`http_client_policy.rs:29-43`). Users following
Gemini-style docs paste `?key=...`: the secret then lives in plaintext roaming `settings.json`, `.bak`, exports and
`ProviderView.endpoint_url`, bypassing the Credential Manager design. Fix: reject/strip `key`/`api_key`/`token`-like query
params with a "put it in the API key field" error.

## Checked, no defect
Double hotkey (busy -> Ignore, open -> Close); popup close mid-stream (abort + id check); stale run/session ids; Retry/model
switch mid-stream (`Run` ignored while Streaming -> "busy"); screen vs text session (Selecting ignores everything but
Close/Hotkey/CaptureFinished; `reopen` blocks restore while overlay is up); paste target identity checked in
`clipboard_paste::prepare` before hide; update `Restore` drop guard re-registers hotkeys on every failure path, `installing`
flag cleared on panic; no main-thread self-wait (`changing` lock never taken on main thread after setup; registration done
without holding `commands`); open_link scheme/userinfo validated, only scheme logged; logs carry no text/URLs/titles.

## Unresolved questions
1. Ctrl+Alt+S default is a global grab of IntelliJ/Android Studio "Settings" and AltGr+S (Polish ś); accepted trade-off?
2. `capture_flow.rs:210`: saved popup pick overrides a command's own configured model for command hotkeys; intended?
3. `popup_recovery::on_destroyed` builds a webview inside a window-event handler, which `tool_window.rs:120` and Tauri docs
   (`webview_window.rs:115`) say deadlocks on Windows; was the rebuild path verified at runtime?

Status: DONE_WITH_CONCERNS
Summary: No Critical/High; 3 Medium (text-bearing global events, main-thread durable write in model_pick_save, tokio
workers parked by blocking dialogs/IO) and 7 Low races/hygiene items, all with file:line evidence.
