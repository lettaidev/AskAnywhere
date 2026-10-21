# Gate 2a spike review (phase 2, UI gate)

Date 2026-10-21. Advisory only, no code changed. Scope: uncommitted 2a diff on `main` (after 13cd300).
Verified: `cargo test --workspace` 21 pass (13 app shell + 5 core + 3 platform; 1 ignored doctest), `cargo fmt --check` clean, all files < 200 LOC (largest `popup_window.rs` 191).
Dependency claims were checked against vendored sources: tauri 2.12.4, tauri-runtime-wry 2.12.2, tao 0.37.1, wry 0.57.0, global-hotkey 0.8.0, tauri-plugin-global-shortcut 2.4.1.

## Overall
The spike is tight and matches the spec's show → activate → verify sequence. Thread affinity holds today. No Critical issues.
The main weakness: the only way a session ends is an Esc IPC call from the webview, so the hotkey can go dead. That affects how trustworthy the 50-run gate numbers are. One latent IPC trust-boundary issue (event listen scope) needs a rule before more windows exist.

## Critical
None.

## High

**H1. The session can only end through the webview's Esc IPC, so the hotkey goes dead** — `hotkey_manager.rs:78-82`, `popup_window.rs:50-106`
- `session_active` means "popup is visible", but the spec's guard only covers `Capturing`/`Applying`. The only code that clears it is `hide()`, reached only through `popup_dismiss`.
- Ways it gets stuck:
  - (a) The user clicks another app. The popup stays visible on top and later hotkey presses are ignored. The only trace is a `debug!` line, which the INFO filter drops. The user has to click the popup and press Esc.
  - (b) Activation `Failed` and the user never clicks the popup. Same as (a).
  - (c) The WebView2 renderer crashes, a JS exception hits the key handler, or the page is stuck. The session stays active until the app restarts.
  - (d) `show_without_activation` returns an error (`popup_window.rs:59-62`). The code still runs `activate_and_verify` on a hidden window, which can make an invisible window foreground and swallow keys. The session stays active.
- Effect on the gate: in `measure-hotkey-latency.ps1`, one failed activation sends Esc to Notepad, and every remaining run is silently ignored.
- Fix:
  - If the hotkey is pressed while the popup is visible and nothing is capturing or applying, re-run position + `activate_and_verify` (or toggle hide). Don't ignore the press.
  - On a show error: `hide` + `end_session` + return.
  - Log ignored presses at INFO.
  - Click-away policy (hide or keep): see the questions at the end.

## Medium

**M1. `core:event:allow-listen` lets the popup receive every app event, not just its own** — `capabilities/popup.json:10-11`
- Verified in tauri 2.12.4:
  - `event/listener.rs:346-351` (`match_any_or_filter`): a JS listener registered with `target: Any` matches every event.
  - `manager/mod.rs:567`: `emit_to` runs that filter across all webviews.
- So popup JS can call `listen(name, cb, {target:{kind:'Any'}})` and receive events that were `emit_to`'d to a future settings window. Popup JS can be reached by LLM output.
- No leak today: `popup-shown` is the only event.
- Fix (pick one):
  - Replace the event with a `tauri::ipc::Channel` that the popup hands over in a command (scoped to that caller).
  - Add a code-standards rule: "events carry no sensitive data; settings/secrets use channels or command responses". Add a test when the settings window lands.

**M2. Placement is wrong when monitors use different DPI** — `popup_window.rs:172-187`
- `outer_size()` is the size at the popup's current monitor DPI.
- After `SetWindowPos` moves it to a monitor with a different DPI, tao's WM_DPICHANGED handler (`tao event_loop.rs:~1925-2050`) resizes it. Going from 100% to 150%, a 420×320 popup becomes about 630×480 and can spill up to 210/160 px past the work area at the right/bottom edge.
- Common setup: a 150% laptop screen plus a 100% external monitor.
- Fix: use `inner_size / window.scale_factor() * monitor.scale_factor()`, plus the frame (zero when undecorated), as the size passed to the clamp.

**M3. The activation retry can attach our UI thread to a hung foreground thread** — `foreground_window.rs:75-84`
- The retry runs exactly when the foreground app is not cooperating.
- `AttachThreadInput` to a hung thread can stall our UI thread inside `SetForegroundWindow`/`SetFocus`.
- Fix: skip attaching when `IsHungAppWindow(GetForegroundWindow())` is true and go straight to `Failed`. 2b already needs `IsHungAppWindow`.

**M4. WebView2 focus is not verified (spec RT-2 says "verify … and WebView2 GotFocus")** — `foreground_window.rs:108-118`, `popup-app.svelte:26-30`
- `focused` comes only from `GetForegroundWindow()==popup`. `document.hasFocus()` is logged but never acted on.
- If the window is foreground but WebView2 has no focus, the UI shows "focused" and keystrokes are lost. That is the failure the fallback state exists for.
- Fix: after the double rAF, if `activated && !document.hasFocus()`, set `focused=false` (show the hint) and log the outcome as a separate result.

**M5. The measurements may flatter the gate** — `tools/measure-memory.ps1`, `spike-gate-results-report.md:11`
- Private working set after `MemoryUsageTargetLevel=LOW` (plus `IsVisible=false`) is a trimmed figure. Pages are still committed and fault back in on show.
  - Report `Commit_MB` (already collected) next to private WS in the gate table.
  - Measure first-show latency after ≥10 min hidden idle. The 50 warm runs at 0.9 s cadence never hit the trimmed state, which is what users actually experience.
- If perf counters are unavailable, `PrivateWS_MB` is `$null` and the script prints "Total 0 MB", which reads as a pass (fail-open). Throw when `$perf.Count -eq 0`.

**M6. Alt+F4 in the popup probably quits the app (not verified, the app was not run)** — `lib.rs:59-73`
- There is no `CloseRequested` handler. `popup` is the only window, and by default Tauri exits when the last window closes.
- Fix: handle `WindowEvent::CloseRequested` for `popup` → `prevent_close()` + `popup_window::hide`.
- Verify manually.

## Low

- **L1** `hotkey_manager.rs:64-65`: the comment says the handler runs on the main thread.
  - `Released` events are actually dispatched from a `std::thread::spawn` loop (`global-hotkey-0.8.0 windows/mod.rs:157-169`).
  - Safe today only because the Pressed filter runs first. Document that nothing may run before the filter.
- **L2** `lib.rs:19-29`: command bodies are not wrapped in `ffi_guard!`.
  - Sync commands run inline inside WebView2's WebResourceRequested COM callback.
  - There is no `catch_unwind` in the tauri/wry IPC path (grep-verified), so a panic aborts the process.
  - The bodies are panic-free today. Guard them anyway, or document the exception in code-standards.
- **L3** `lib.rs:16-17`: the main-thread claim is verified.
  - `#[tauri::command]` without `async` becomes `body_blocking` (tauri-macros 2.7.4 `wrapper.rs:245,398`) and runs inline.
  - WebView2 events fire on the UI thread.
  - It is fragile: adding `async` silently moves the Win32 focus calls off-thread. Add `debug_assert!` on the main-thread id in `show`/`hide`, or a "never async" note on the commands.
- **L4** `popup_window.rs:89-104`: `restore_foreground` runs after `SW_HIDE`.
  - It works because Esc was our last input event.
  - Hides that aren't triggered by input (timeout, tray, H1 fix) may lose foreground rights. Call `SetForegroundWindow(previous)` first, then hide.
  - Stale/recycled HWND risk is acknowledged and deferred to 2b `TargetWindow`.
- **L5** tao's internal VISIBLE flag goes stale (the design decision you asked about).
  - No current call relies on it:
    - `apply_diff` returns early on an empty diff (`window_state.rs:318`).
    - WM_DPICHANGED only touches MAXIMIZED, which is never set.
    - `is_visible()` uses `IsWindowVisible`.
    - `set_focus` is unused.
  - Latent risk: any tao flag-changing call on the popup while it is visible (`set_always_on_top`, `set_resizable`, `set_focusable`, `set_decorations`, `show()`) runs `ShowWindow(SW_HIDE)` (`window_state.rs:406-410`) and rewrites `GWL_EXSTYLE`. Record this invariant in the `popup_window.rs` module doc.
- **L6** `Cargo.toml:18`: the comment "tauri itself still uses 0.61" is wrong.
  - The lock now has only `windows 0.62.2`; 0.61.3 was removed by this diff, so tauri 2.12.4 already uses 0.62.
  - The bump removed a duplicate. Fix the comment. Passing handles as `isize` is still fine.
- **L7** `platform_types.rs:5-6`: the doc says handles are re-validated with `IsWindow`. Only `restore_foreground` does that.
- **L8** `hotkey_manager.rs:50-61`:
  - Use `#[expect(dead_code, reason = "tray toggle, phase 7")]` instead of `allow`.
  - `set_paused(false)` when not paused re-registers and logs a spurious warning.
- **L9** `foreground_window.rs:42-46`: `move_flag = SWP_NOACTIVATE` is used as a placeholder flag, which is confusing. Use `SET_WINDOW_POS_FLAGS(0)`.
- **L10** `latency_stats.rs`:
  - Samples grow without bound, and the instrumentation ships in release builds. Cap or feature-gate it before phase 8.
  - `popup_window.rs:111-137` holds the mutex during tracing file I/O (nit).
- **L11** Measurement scripts:
  - `measure-hotkey-latency.ps1:37,47`: line-skipping breaks if the 1 MB size rotation happens mid-run, and frames go missing silently. Record the byte offset, detect a shrinking file, or filter by seq.
  - `measure-idle-cpu.ps1:39-43`: the process list is fixed at the start, so processes that exit give a negative delta and new ones are missed.
  - `measure-memory.ps1`: the tree walk does not guard against PID reuse (compare `CreationDate`). `Get-Process -Name | Select -First 1` picks an arbitrary process if dev and release both run.
- **L12** Startup is labeled "process start → page mounted" (`spike-gate-results-report.md:9`), but `Instant` is taken at `run()`, which excludes loader and DLL init. The report contradicts itself (line 20). Rename it, or use `GetProcessTimes` creation time.
- **L13** `popup-app.svelte:9`: the prompt text stays in the hidden webview across sessions. Clear it on hide in phase 3. The prompt is never sent or logged (verified).
- **L14** The Pressed-only and main-hotkey filter is not unit-tested; the one test only exercises the AtomicBool. Extract a pure predicate and test it.
- **L15** The ACL test `popup_may_invoke_its_granted_command` now runs real user32 calls on the mock HWND `isize::MIN` (tauri `mock_runtime.rs:865-871`). Harmless, but note it.
- **L16** Untracked `.claude/.env.example` (a tooling template with empty values) is unrelated to 2a. Keep it out of the 2a commit.
- **L17** Per-monitor v2 DPI awareness is set programmatically by tao (`dpi.rs:20-29`), not via the manifest as the spec says. Acceptable; record the deviation.

## Verified OK
- **Thread affinity:**
  - Pressed handler: global-hotkey's hidden-window wndproc on the main thread.
  - `with_webview` on the main thread runs synchronously (`tauri-runtime-wry lib.rs:263-280`), so `SetIsVisible(true)` runs before `ShowWindow`.
  - Getters on the main thread don't deadlock.
- `AttachThreadInput` is always undone (no panic path between attach and detach). Attach is skipped when `fg_thread==0` or the thread is our own.
- `SetFocus(top-level)` → wry's parent subclass WM_SETFOCUS → `controller.MoveFocus` (`wry webview2/mod.rs:1325-1327`, subclass on the parent at 1351).
- Config windows are created before the `setup` hook (`tauri app.rs:2691-2698`), so `popup_window::init` finds the popup.
- `MOD_NOREPEAT` is used (global-hotkey `windows/mod.rs:78`), so holding the hotkey does not repeat.
- **seq/pending_frame:**
  - Stale reports are dropped by the seq mismatch.
  - rAF pauses while the page is `IsVisible=false`, so a frame from a dismissed show cannot be counted against the next one.
  - seq 0 is logged once.
- **Placement:** the flip + clamp math is correct, including negative origins and oversized popups.
- **Esc during IME:** `isComposing` guard. Unikey/EVKey don't compose, so this is fine pending the manual test.
- **IPC surface:** `popup_frame_presented(u64, bool)` is serde-validated, does O(1) work per call, logs once per show, and returns no data. No user text is logged anywhere.
- **Log regex:** the file layer has `with_ansi(false)` (`core logging.rs:37-39`), and tracing fmt prints the message before the fields, so the regexes match `popup first frame seq=1 latency_ms=72.8984 webview_focused=true` and `popup shown seq=… outcome=Activated`.
- **Script math:** `[double]` casts are culture-invariant, the percentile is nearest-rank (matches Rust), and the `IDProcess` mapping is correct (`_Total`/`Idle` colliding on 0 is harmless).

## Spec checklist (2a)
| Step | Status |
|---|---|
| 1 Hotkey manager | Pressed-only, re-entrancy and pause done. Single hotkey, no table (YAGNI, fine). Guard semantics broader than spec (H1). |
| 2 Show/activate/fallback | Done. WebView2 focus not used for verification (M4). `AllowSetForegroundWindow` not needed (we are the caller). |
| 3 Memory level + instrumentation | Done, plus `IsVisible=false` (justified by measurement). |
| 4 IME | Manual, pending. |
| 5 RAM/CPU/startup | Measured. See M5 and L12 before the UI decision. |

## Recommended actions (priority)
1. H1: hotkey re-activates or toggles while visible; on a show error, end the session; log ignored presses at INFO. Re-run the 50-run script after this.
2. M6: CloseRequested → hide.
3. M4: unfocused-webview fallback.
4. M1: a decision on events vs channels, plus a code-standards rule.
5. M5: add commit MB and a cold first-show latency to the gate report.
6. M2, M3: before 2b (both are cheap).
7. Low items as convenient. Fix L6/L7 comments in the same commit.

## Unresolved questions
1. Product policy when the popup loses activation (click-away): auto-hide, keep visible, or re-activate on the next hotkey? This decides the H1 fix.
2. Alt+F4 behaviour (M6) needs an empirical check; I did not run the app.
3. Should latency instrumentation ship in release builds after the gate?
4. I did not check the dependency publish-age rule for `tauri-plugin-global-shortcut 2.4.1` / `webview2-com 0.39`.

Status: DONE_WITH_CONCERNS
Summary: The 2a spike works and follows the spec. The main risk is that the session only ends through the webview's Esc IPC (dead hotkey after click-away, failed activation or a renderer crash); the event-listen scope and mixed-DPI sizing are latent issues.
Concerns/Blockers: Fix H1 before collecting the 50-run focus/latency numbers, or one failed run will invalidate the rest.

## Disposition (main session, 2026-10-21)

- H1 fixed per phase-3 session table ("Ready" row: hotkey → close): press while popup open closes it (`PressAction::Close`), so a click-away / dead webview can never strand the hotkey; failed show → `hide()` + return; close logged at INFO. Unit test `press_toggles_and_never_gets_stuck`. Click-away itself keeps the popup (table: blur → close only if setting on; setting arrives phase 5). The pre-fix 50-run had 50/50 `Activated`, so it was not invalidated; re-run pending on fixed release build.
- M1: rule added to code-standards (events carry ids/state only; per-window data via command return / Channel).
- M2 fixed: clamp uses size scaled by target monitor / current scale factor.
- M3 fixed: `IsHungAppWindow` check before `AttachThreadInput`.
- M4 fixed: UI shows "Click to focus" when `document.hasFocus()` is false at first frame (unit-tested callback).
- M5: memory script reports commit MB (core + total) and warns on missing perf counters; cold first-show latency → pending measurement.
- M6 fixed: `CloseRequested` on popup → `prevent_close` + `hide` (guarded). Manual Alt+F4 check pending.
- L1 comment fixed; L4 fixed (restore focus before SW_HIDE); L5 rule in code-standards; L6 Cargo.toml comment fixed (single `windows 0.62.2`); L7 doc fixed; L8 `#[expect]`; L12 report wording fixed; L13 fixed (`popup-hidden` event clears prompt). Sync-commands-on-main-thread rule recorded in code-standards.
- Not done: L2 (command bodies cannot panic; revisit when phase 3 adds logic), L11 (script edge cases; acceptable for a spike tool), L16 (`.claude/.env.example` stays untracked — will be excluded from commit).
- Release-age check: tauri-plugin-global-shortcut 2.4.1 published 2026-10-10, webview2-com 0.39.1 2026-03-11 — both > 1 day.
