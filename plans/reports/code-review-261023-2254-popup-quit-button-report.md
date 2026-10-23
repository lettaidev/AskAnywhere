# Code Review: Popup Quit Button

Scope: quit_app hunks only (session_commands.rs:151-156, lib.rs:178, build.rs:22, capabilities/popup.json:21,
ipc_acl_tests.rs:279-291, ipc.ts:103, icon.svelte:36, popup-app.svelte:115-125/303-327/551-559, README:25,
system-architecture.md:41). Static review: the Bash tool failed with a profile parse error ("-c: line 186: unexpected
EOF"), so `git diff` and gates were not re-run. fmt/clippy/tests were reported green by the caller.

## Critical / High / Medium

None found.

## Checks

(a) Criteria
- Quit sits left of Settings in the same `{#if}` block (popup-app.svelte:303-327), so it shows exactly when Settings shows.
  The setup screen and the locked/capture view show neither. Both are hidden during streaming and applying, so a click
  cannot start the quit wait in the middle of a paste from the popup. The tray can still do that, as before.
- There is no confirmation, which matches the user's request. Enter on a focused button activates it natively
  (popup-keymap.ts:62 `!ctx.onButton`), and the prompt-focus `$effect` does not take focus from buttons. No new key path.
- Popup close, focus return and clipboard restore go through the unchanged `app_quit::quit` → `stop_work`
  (app_quit.rs:39-59). The real-app check confirms this.
- ACL: the grant is in popup.json only. Denial is checked for settings/history/onboarding/other. No other grants changed.
- Lucide `power` path data matches upstream. Lucide (ISC) is already credited in the icon header, so no new notice is needed.

(b) Regressions
- tray_menu.rs:187 and app_updater.rs:134 still use the same `quit`/`stop_work`. app_quit.rs is untouched.
- The onboarding chain test (ipc_acl_tests.rs:181-192) and the history test (220) chain POPUP_ONLY. `quit_app` is not
  in POPUP_ONLY, so those tests do not exercise it, but the new test covers onboarding and history denial. Keeping it
  out of POPUP_ONLY is correct: `popup_may_invoke_its_commands` would invoke it, which would start a quit thread in the
  mock app.
- Footer: `.tools` is `flex-shrink:0` with icon-only buttons in the answer state. The popup is 600 px wide
  (tauri.conf.json:19). In the idle state the labels "Quit" + "Settings Ctrl+," plus 3 key hints fit; the longest
  Vietnamese strings are "Thoát"/"Cài đặt". The caller's UIA check covered both states.

(c) Contracts: one new additive command (no args, returns unit). No existing signature or grant changed.

(d) Pattern fit: follows code-standards.md:30-34 (APP_COMMANDS → popup capability → ipc.ts wrapper → ACL test).
The JS double-click guard mirrors `openSettings`. The CSS class `.quit` reuses `.settings-link`.

(e) Main-thread safety: the sync command runs inline on the UI thread, but `quit()` only spawns a thread and returns
(app_quit.rs:18-26). The worker then blocks on `set_paused` (registration posted to the main thread) and
`run_on_main_thread(close_session)`. The main thread is free by then, so there is no deadlock. If the spawn fails,
`app.exit(0)` runs inline, which is the same as the tray. If tray Quit and popup Quit run at the same time, two worker
threads pause twice and call exit twice, which is harmless and already possible with a double tray click.

## Low (FYI, non-blocking)
- session_commands.rs:1-2: the module doc says "All except the lists take the session id". `quit_app` (like
  `open_settings`/`provider_status`) does not take one. The doc was already stale.
- popup-app.svelte:309: reuses the `tray.quit` i18n key outside the tray. This is fine, but the namespace is now misleading.
- `stop_work` closes the popup only when `current_id()` is Some. `open_settings` falls back to `popup_window::hide`.
  In practice a footer with `view` implies a session, so this has no visible effect.

## Unresolved Questions
- None.

Status: DONE
Summary: Quit button change meets all acceptance criteria. No Critical/High/Medium issues. Main-thread call is safe because `quit()` only spawns a worker.
Concerns/Blockers: Static review only (Bash tool broken); gates not re-run by reviewer.
