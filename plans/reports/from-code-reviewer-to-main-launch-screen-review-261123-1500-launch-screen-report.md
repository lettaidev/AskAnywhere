# Launch screen review (uncommitted, main)

## Scope
- Files: launch_screen.rs (new, 226 LOC), capabilities/launch.json, ui/launch.html, ui/src/launch/* (4), lib.rs, tool_window.rs, build.rs, ipc_acl_tests.rs, vite.config.ts, i18n en/vi
- Gates run: `cargo fmt --all --check` OK; `cargo clippy -p askanywhere --all-targets --locked -D warnings` OK; `cargo test -p askanywhere --locked` 84/84 OK (incl. 4 launch_screen + new ACL test); `pnpm -C ui check` 0/0; `pnpm -C ui test` 53/53. Vite prod build and manual run NOT done.
- Sources checked: tauri 2.12.4 manager/window.rs + window/mod.rs, tao 0.37.1, wry 0.57.0, auto-launch 0.6.0 windows.rs, tauri-plugin-autostart 2.7.0.

## Important

### I1. Two concurrent `show()` calls create two launch windows (criterion 4)
`launch_screen.rs:45-71`. The `get_webview_window(LAUNCH_LABEL).is_none()` check is not atomic with the build. In tauri 2.12.4 the label check (`prepare_window`, manager/window.rs:70) runs before creation and `attach_window` (inserting the label) runs only after `create_window` returns (window/mod.rs:390-415). WebView2 environment creation runs `webview2_com::wait_with_pump` (wry webview2/mod.rs:~370), so the main thread pumps messages for the whole cold-start build. A single-instance WM_COPYDATA delivered then runs the callback, and `spawn_open` starts a second `show` on another tokio worker. Still sees `None`, so a second build starts.
Failure scenarios (user double-clicks the shortcut twice, or clicks again because nothing showed yet, which is exactly the case this feature targets):
- a) Both pass `prepare_window` and two native windows get built. The second `attach_window` overwrites the map entry, so the first window is orphaned. The gen-2 timer closes only the mapped one. When it is destroyed the label leaves the map. The orphan's click calls `close_launch_screen`, which finds no window and does nothing. Result: a frameless, always-on-top, taskbar-less window stays on screen until the user clicks it and presses Alt+F4.
- b) B's build fails with `WindowLabelAlreadyExists` and hits `return` at :69 with no timer. Generation is now 2, so A's timer (gen 1) skips the close and the window never auto-closes.
Fix: serialize `show` with a `static SHOW_LOCK: parking_lot::Mutex<u64>` (generation inside) held across the lookup, build and timer spawn. That is safe because `show` never runs on the main thread. The timer takes the same lock for its compare and close. Bump the generation only after the window exists, or spawn the timer on the Err path too when a window exists.

### I2. `refresh_autostart_entry` can write an all-users HKLM Run entry on an elevated start (criterion 2 / no new side effects)
`launch_screen.rs:97-98`. The plugin builds `AutoLaunch` with the default `WindowsEnableMode::Dynamic` (auto-launch lib.rs:357). `enable()` tries `enable_as_admin` (HKLM Run + HKLM StartupApproved) first and falls back to HKCU only on ACCESS_DENIED (auto-launch windows.rs:46-55).
Scenario: the user has start-with-Windows on (HKCU entry) and once runs the app "as administrator". `is_enabled()` is true, so `enable()` succeeds on HKLM. Effects:
- A machine-wide Run entry now points to an exe in this user's %LOCALAPPDATA% (per-user install, tauri.conf.json:68). Every other user then runs a binary this user can replace.
- The old HKCU entry (no `--autostart`) stays. At login two processes start, and the HKCU one hits the single-instance callback without the flag, so the launch screen shows at login.
- The currentUser uninstaller cannot remove the HKLM entry.
Before this change only an explicit Settings toggle while elevated could do this. Now every elevated start does it silently.
The plan's claim "`enable()` rewrites the HKCU Run value" (phase-01 Context) is false for Dynamic mode, and docs/system-architecture.md:339 ("HKCU Run entry is the source of truth") is false too.
Fix: do not call `enable()` for the refresh. Read the HKCU Run value directly and rewrite only HKCU, and only when it lacks the flag or the path differs (that also avoids rewriting registry and StartupApproved on every start). Alternatively, skip the refresh when the process token is elevated. Consider the same guard for `setting_set` (pre-existing).

## Minor

### M1. Close vs re-show race (narrow)
`launch_screen.rs:78-79, 112-117`. The timer's load-compare-close is not atomic with `show`'s bump. `window.close()` is also asynchronous: the window stays in the map until Destroyed.
Scenario: a second launch lands just as the 3 s timer fires. `show` sees `Some`, skips the build and spawns a new timer. Then the old close completes, the user sees nothing, and the new timer finds no window.
The I1 lock fixes the compare/close part. For the in-flight close, set a "closing" flag under the lock in `close()`. If `show` sees it, wait for Destroyed (or retry the build after the label is gone).

### M2. Esc can never close it in practice
`launch-app.svelte:21`. The window is never focused, and the only way to focus it (a click) already closes it, so criterion 1's "Esc closes" is effectively dead code. Either accept this and drop the Esc claim from the plan and docs, or document it as click-only. Do not add focus.

### M3. Second launch while the first-run guide is open shows the launch screen over the guide
`lib.rs:230-231`. It is always on top, centered over the centered guide. This matches the user decision literally (re-show on second launch), but bringing the guide to the front may be the intended answer for that case. Product question; see the questions at the end.

### M4. Docs / plan not updated
Phase 3 is not done:
- README and docs/system-architecture.md have no mention of the launch window, the `launch` capability or the `--autostart` flag.
- plan.md still lists every phase as `planned`.

## Nits
- `ipc_acl_tests.rs` launch test: add `plugin:event|listen` to the refused list. The capability grants no event permission, so this locks it in.
- `is_autostart(std::env::args_os())` includes argv[0] (`lib.rs:311`). It is harmless, but `.skip(1)` states the intent. The single-instance argv is the same.
- The plan says "Existing window → reuse (show, no focus)". The code doesn't call `show()`. That is fine because the window is never hidden, so it only matters for the plan's accuracy.

## Acceptance criteria
| # | Result | Notes |
|---|---|---|
| 1 | PASS (static), Esc caveat M2 | Centered, 360x200, text keys present in en/vi. The hotkey line is gated on `is_registered && !is_paused`. 3 s timer works except in the races in I1 and M1. `t()` placeholder fill verified. Not run manually. |
| 2 | PASS with I2 caveat | `Builder::arg` exists in 2.7.0. `is_enabled` ANDs HKLM+HKCU StartupApproved, so an entry disabled in Task Manager is never re-enabled (verified, windows.rs). Elevated start writes HKLM (I2). |
| 3 | PASS | The `if wanted { onboarding } else if !autostart { launch }` order is correct. |
| 4 | FAIL | Two windows possible (I1). The webview is never built on the main thread (spawn_open, which runs on a tokio worker) — that part passes. |
| 5 | PASS (static) | `WebviewWindowBuilder::focused(false)` sets both window and webview focus off. tao uses `MARKER_DONT_FOCUS` → SW_SHOWNOACTIVATE, and wry skips MoveFocus. No `set_focus`. `foreground_changed` only matches the target hwnd. |
| 6 | PASS | The popup is a config window that always exists. `on_window_event` returns early for the launch label. The ExitRequested rebuild guard covers the popup gap. |
| 7 | PASS | launch.json grants only `allow-close-launch-screen`. The ACL test checks it is allowed for launch, denied for 5 other labels, and that launch is denied all other groups plus window/quit/open_link. The plugin-scan test includes launch.json. |
| 8 | PASS | main.rs checks the uninstall flag at `nth(1)`. The Run entry adds `--autostart` as a later argument, so the uninstall check is unaffected. Extracting `disable_browser_shortcuts` is behaviour-identical. Popup, hotkey and tray code is untouched. All tests green. |

Other checks:
- CSP: PASS (static). launch.html loads a module script from 'self'. Styles are in the component's `<style>`, which gets extracted; no `style=` attributes. `rise-in` comes from theme.css. The prod build was not run.
- navigation_guard: PASS. It is a plugin, so it covers all windows, and launch.html is same-origin.
- Code standards: argv and the fragment are not logged, and the single-instance closure is still wrapped in `ffi_guard!`. Calling `invoke` directly without an ipc.ts wrapper matches the onboarding pattern; strictly, the rule says add a wrapper (nit).
- Fragment data: language, theme and hotkey only; no PII.

## Unresolved questions
1. M3: on a second launch while the guide is open, should the guide come to the front instead of showing the launch screen?
2. Is an elevated run a supported scenario at all? This decides whether the I2 fix is "write HKCU only" or "skip when elevated".

Status: DONE_WITH_CONCERNS
Summary: The implementation is clean and all gates pass, but `show()` has a check-then-build race that can leave two (one orphaned, unclosable) launch windows, which fails criterion 4. The autostart refresh uses Dynamic mode, so an elevated start writes a machine-wide HKLM Run entry.
Concerns/Blockers: I1 (needs a lock around show/timer), I2 (refresh must write HKCU only); docs phase 3 pending.
