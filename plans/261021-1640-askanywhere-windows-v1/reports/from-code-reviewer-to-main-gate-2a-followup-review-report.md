# Gate 2a follow-up review (watchdog, native title bar, Esc, latency script)

Date 2026-10-21. Advisory only; no code changed. Scope: `main_thread_watchdog.rs` (new), `popup_window.rs`, `lib.rs`, `tauri.conf.json`, `foreground_window.rs` (imports), `popup-keys.ts`/test, `measure-hotkey-latency.ps1`, `docs/code-standards.md` Popup window section.
Sources checked: tao 0.37.1, tauri 2.12.4 (cargo registry).

## Gates
| Check | Result |
|---|---|
| `cargo clippy --workspace --all-targets -D warnings` | pass |
| `cargo test --workspace` | pass: 14 app shell + 5 core + 3 platform tests (1 doctest ignored) |
| `cargo fmt --all --check` | pass |
| `pnpm -C ui check` | 0 errors, 0 warnings (115 files) |
| `pnpm -C ui test` | 6/6 pass |

## Critical / High
None.

## Medium

**M1. The watchdog measures how old the last *processed* heartbeat is, not how long the main thread has been stuck. This causes false and inflated "not responding" logs.** `main_thread_watchdog.rs:65-80`
- `last_beat` is read right after the new beat is posted. Even when everything is healthy, the value is already about 2 s old.
- Scenario A (inflated stall): the beat posted at time c is processed. The main thread blocks at c+1.9 s and recovers at c+4.1 s, so the stall lasted 2.2 s. The beat posted at c+2 is still unprocessed. At c+4 the watchdog computes silent = 4000 ms and logs `main thread not responding silent_ms=4000`. Every stall between about 2 and 4 s can be reported as at least 4 s, which defeats the "warn just before Windows' 5 s ghosting" design.
- Scenario B (sleep/hibernate): on Windows, `Instant` uses QueryPerformanceCounter, which keeps counting while the machine is suspended. After the laptop resumes, the first check sees the heartbeat from before the suspend and logs `main thread not responding step=Idle silent_ms=<suspend length>`, then `responsive again` 2 s later. That is a false pair on every resume.
- Fix: track the oldest heartbeat that has *not* been answered.
  - Store `posted_at` (watchdog clock) plus a sequence number when posting. The main thread stores the sequence number it handled.
  - Warn when `acked < posted_seq` and `now - posted_at(first unacked) >= 4 s`.
  - Or count consecutive checks where the beat was not answered (two misses means at least 2 s of real stall, not inflated). Either way, a suspend shows up as one quickly answered beat, not a stall.
- Also log the stall length on recovery (`stalled_ms`). Today `responsive again` does not say how long the hang lasted, which is the most useful fact.

**M2. The step marker is left on a non-Idle value after `init()` and after a caught panic, so unrelated stalls are blamed on popup steps.** `popup_window.rs:161-165`, `178-179`
- `init()` → `set_webview_hidden` sets `Step::WebviewVisibility`, and nothing resets it until the first hotkey show/hide.
- Scenario: a cold-boot startup stall, or any main-thread hang before the first hotkey press (WebView2 page load, IPC), is logged as `step=WebviewVisibility`. That points the investigation at the wrong call.
- The same happens if `show`/`hide` panic: `ffi_guard!` in the hotkey handler and in `CloseRequested` catches the panic, and the step stays stale until the next show/hide.
- Fix: make `enter` return an RAII guard that restores the previous step on drop (`let _step = watchdog::enter(Step::X);`). This covers early returns, panics and nesting (`set_webview_hidden` inside `HideWindow`). Minimum fix: call `enter(Step::Idle)` at the end of `init`.

**M3. The watchdog unit test races with the ACL test on the shared global, so the test suite can fail at random.** `main_thread_watchdog.rs:95-102` vs `lib.rs:125-129`
- `step_round_trips_through_the_atomic` writes and reads the process-wide `CURRENT_STEP`.
- `popup_may_invoke_its_granted_command` runs the real `popup_dismiss` → `hide()`, which calls `enter(RestoreFocus/…/Idle)`. Both tests are in the same test binary, which runs tests in parallel by default.
- Failure scenario: `hide()` stores a step between the test's `enter(step)` and its `assert_eq!` → intermittent CI failure.
- Fix: test the decode table without touching the global: `for (i, s) in Step::ALL.iter().enumerate() { assert_eq!(*s as u8 as usize, i); }`.

## Low

- **L1** `popup_window.rs` is 218 LOC (it was 191; the project rule is under ~200). `popup_position` (`193-214`) is placement logic. Moving it into `popup_placement.rs` (the existing boundary) brings the file under 200.
- **L2** `main_thread_watchdog.rs:31-39`: `Step::ALL` is a hand-written `[Self; 7]`. If a new variant is added but not listed there, it silently decodes as `Idle`, and the test only iterates `ALL`, so it would not catch it. Add `const _: () = assert!(Step::ALL.len() == Step::Emit as usize + 1);` or a decode `match`.
- **L3** `main_thread_watchdog.rs:57` says the thread "exits when the event loop is gone". On Windows, tao calls `process::exit` at the end of `run`, so the thread is killed in the middle of its sleep. The `is_err()` return is practically unreachable. Harmless; reword the comment.
  - Idle cost: the main thread now wakes every 2 s (tao `UserEvent` → Tauri handler → `MainEventsCleared`/`RedrawEventsCleared`). This is negligible, but idle CPU is a gate metric, so re-run `measure-idle-cpu.ps1` once.
- **L4** Title bar geometry (`popup_window.rs:196-213`):
  - Including the caption in `outer_size` is correct, so the clamp keeps the caption inside the work area.
  - `SetWindowPos` coordinates and `outer_size` also include DWM's invisible frame borders. I did not verify their width for a non-resizable `WS_CAPTION` frame. The effect is cosmetic: the visible popup sits a few px further from the cursor and a few px inside the right/bottom edges.
  - Scaling the caption height by `dpi_ratio` is approximate. Acceptable.
- **L5** `measure-hotkey-latency.ps1`:
  - `76,81`: these lines print the requested `$Runs`, not the number of runs completed, when the loop stopped early. The gate line `X/$Runs` then reads as a partial failure instead of an aborted run. Track `$completed`.
  - `77-78`: "First run latency" is only the cold case if the popup sat hidden for a long time before the script started. The 5 s start delay is not cold. If run 1's frame line is missing, `[0]` is run 2's value. Label it as such or filter by seq.
  - `3`: the `.SYNOPSIS` starts with "Gate 2a", a plan label (borderline under the Stable Code Artifacts rule).
- **L6** Plan labels in code comments: `hotkey_manager.rs:4-6` ("phase-3 table", "gate 2b"), `:64` (`reason = "… phase 7"`), `popup-app.svelte:7-8` ("gate 2a", "phase 3"). These are from earlier rounds but violate the project's Stable Code Artifacts rule; describe the behaviour instead.
- **L7** The untracked `image_debug/` folder (desktop screenshots + `desktop.ini`) is not gitignored. Keep it out of the 2a commit (`git add -A` would pick it up).
- **L8** `popup_window.rs:125`: `popup hidden` is logged even when `popup()` returned `None` or the popup was already hidden (for example, a second queued Esc). It is only noise.
  - Separately, the core file logger writes under a synchronous mutex. If the main thread ever stalls *inside* a log write, the watchdog's warn blocks too and the stall goes unlogged. Corner case; informational.

## Verified OK
- **No false positive during caption drag or the system menu.** These modal loops run from `DefWindowProc` while tao's handler is not borrowed. `runner.should_buffer()` is therefore false (`tao runner.rs:143-148, 208-226`), and `USER_EVENT_MSG_ID` is dispatched inside the modal loop (`event_loop.rs:2348-2353`), so heartbeats keep being processed. Heartbeats would only be buffered by a modal loop started *inside* a tao event handler (for example, a future `MessageBox` in `on_window_event`).
- **Breadcrumbs cover every main-thread blocking call in show/hide:** `with_webview` (synchronous on the main thread), the `popup_position` getters (under `ShowWindow`), `activate_and_verify`, `restore_foreground`, `SW_HIDE` and `emit_to`. Every show/hide path ends at `Idle`; the failed show path → `hide()` → `Idle`.
- **Heartbeat backlog during a stall** is one boxed closure plus an `Arc` per 2 s, bounded by the stall length. `Relaxed` ordering is fine for diagnostics. tracing is `Send`/`Sync`, so logging from the watchdog thread is safe.
- **`decorations: true` with raw Win32:**
  - tao builds `WS_CAPTION|WS_SYSMENU`, with no `WS_SIZEBOX`/`WS_MAXIMIZEBOX`/`WS_MINIMIZEBOX` (`window_state.rs:241-251`). Caption double-click, Win+Up and snap cannot maximize the popup.
  - Windows checks `WS_EX_NOACTIVATE` at activation time, so toggling it with `SetWindowLongPtrW` needs no `SWP_FRAMECHANGED`.
  - The close button and the system menu's Close → `WM_CLOSE` → `CloseRequested` → `prevent_close` + `hide`.
  - The code-standards claim about undecorated windows matches tao (`event_loop.rs:2074-2079`, `window_state.rs:241`).
- **No regression in the hotkey toggle or the hide paths** (code unchanged apart from the breadcrumbs). The ACL tests pass. `foreground_window.rs` only has an import reflow, and no leftover `refresh_frame` was found.
- **Esc:** the test proves `isComposing` is ignored. Behaviour per user decision; not flagged.
- **Script:**
  - `[ref]$int` → `out uint` binds correctly on PowerShell 5.1 (run here: pid resolved, type UInt32).
  - A null foreground window → pid 0 → "Idle", which does not match, so the run stops (fail-safe).
  - `-ne` is case-insensitive, so "Notepad" matches.
- **Docs** (Popup window section): accurate and concise.

## Recommended actions
1. M1: switch to unanswered-heartbeat-age detection and log the stall length on recovery.
2. M2: RAII step guard (or at least `Idle` after `init`).
3. M3: make the watchdog test free of global state.
4. L1 (move `popup_position`), L2, L5 counters, L6 comment cleanup, L7 ignore `image_debug/`.

## Unresolved questions
1. Should a suspend/resume gap be logged at all (for example, a separate `info!("clock jump")`) or just suppressed?
2. L4: the invisible-border width for a non-resizable captioned frame was not measured. Check it with `DwmGetWindowAttribute(DWMWA_EXTENDED_FRAME_BOUNDS)` if pixel-exact placement matters.
3. Does the watchdog ship in release builds after the gate (same question as latency instrumentation)?

## Disposition (main session, 2026-10-21)

- M1 fixed: one heartbeat in flight at a time; counts consecutive unanswered checks, warns after 2 (≥ 4 s), logs approx. stall length on recovery. One-off gaps (sleep/resume) no longer warn. Answers Q1: suppressed.
- M2 fixed: `enter` returns a `StepGuard` that restores the previous step on drop (also on unwind); no manual `Idle` resets; `init` covered by `set_webview_hidden`'s guard.
- M3 fixed: test checks `Step::ALL` against discriminants via pure `from_raw`; no global writes.
- L1 fixed: `popup_position` moved to `popup_placement.rs` (`popup_window.rs` now 194 lines).
- L2 accepted: hand-written table + test kept (small enum).
- L3 fixed: comment reworded; idle CPU re-measured after fixes: core 0.000 %, tree 0.026 % of one core.
- L4 accepted: cosmetic, not measured.
- L5 fixed: completed-run count, cold-case comment, plan labels removed from tool synopses.
- L6 fixed: plan labels removed from `hotkey_manager.rs`, `platform_types.rs`, `popup-app.svelte`.
- L7: `image_debug/` (user screenshots) excluded from the commit.
- L8 accepted: `popup hidden` on every hide path marks the end of each session.
- Q3: watchdog stays in release (cost ~0, gives evidence for field freezes); revisit in phase 8 hardening.
- Checks after fixes: fmt, clippy -D warnings, cargo test (22), svelte-check, vitest 6/6 pass; release rebuilt and relaunched.
