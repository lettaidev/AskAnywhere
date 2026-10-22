# Gate 2b capture/paste: code review (advisory)

Date: 2026-10-22 · Scope: uncommitted 2b changes (platform crate capture/paste/clipboard/UIA/input, app shell flows, popup UI, tools, matrix doc). ~2.6k LOC read in full.

**Automated checks NOT run.** In this session the Bash tool returned no output for anything, even `echo` or `exit 3`, and a sandbox bypass was denied. So `cargo fmt/clippy/test`, `pnpm -C ui check/test`, `git diff` and `git status` were not run. Everything below comes from reading the code. The main session must run the quality gates before commit.

## Verdict
The design follows the plan closely and the code is careful: no lock is held across a cross-thread SendMessage, it handles the `SetClipboardData(NULL)` return correctly, the `GetMessageW` -1 case is handled, hook state lives in thread-locals, and `ffi_guard!` is used everywhere it should be. Even so, 4 High issues should be fixed or explicitly ruled on before the manual matrix. 2 of them lose user data (the clipboard) and 1 can run commands in a terminal.

## Critical
None found.

## High

**H1. Clipboard changed by a non-target owner → no restore → the user's clipboard is overwritten for good**
`clipboard_capture.rs:60-63`. After our Ctrl+C the sequence changes. If `GetClipboardOwner()` does not map to the target pid or a direct child, the code returns `Empty` and skips the restore. Cases where the *target itself* is the writer but fails that check:
- UWP/AFH apps (Calculator, Store, Sticky Notes, old Mail, …). The foreground hwnd belongs to `ApplicationFrameHost.exe`, but the writer is the app process, which is not a child of AFH.
- Apps that call `OpenClipboard(NULL)`. The owner becomes NULL, so `owner_pid()` is 0. Windows Terminal may do this; unverified.
- Writers that are grandchildren of the target.

In all these cases the selection we copied replaces the user's clipboard and is never restored. This also departs from the plan, which says "skip restore if sequence **unchanged**" (phase-02 l.49).
Fix: accept as "ours" any change that arrives within COPY_WAIT while the target is still foreground and the owner is (a) NULL, (b) the target or a descendant, or (c) the pid of the target's focused hwnd or the AFH CoreWindow child. Or simplest: restore whenever the sequence changed and nothing but our Ctrl+C could have caused it. The key guard already blocks user copies. Resolve the real pid for `ApplicationFrameWindow` in `foreground_target` as well; UIA and `render()` have the same problem.

**H2. One-shot `is_in_front` right after the foreground handoff → spurious `TargetChanged`, and the result is lost silently**
`clipboard_paste.rs:59-60` and `target_window_info.rs:59-71`. `hide()` calls `SetForegroundWindow(target)`, but the target thread restores child focus only when it processes WM_ACTIVATE, which happens asynchronously. A thread's focus is NULL while it is deactivated. `wait_all_keys_up` returns on its first poll after a mouse click, so `focused_child()` can still be NULL or the top-level window when it is compared with the recorded `focus`. The result is `TargetChanged` after the popup has already hidden. There is no UI feedback (re-show is deferred), so the result is lost. Expect flaky failures in Word, Electron and slow apps.
Fix: before `offer`, poll `wait_until(~300 ms, || is_in_front(target))`. Keep the immediate re-checks around `SendInput`.

**H3. Terminals: Insert below presses Enter (runs the command line), and Replace pastes multi-line text into the shell**
`paste_flow.rs:129-138` has no terminal case, and `builtin_skip_lists.rs:27-34` treats `cmd.exe` and `powershell.exe` as paste targets.
- Insert below = Right, Enter, Ctrl+V. Enter runs whatever is on the prompt.
- Replace in classic conhost pastes the uppercased text. Each newline runs a line as a command; conhost has no multi-line paste warning.
Windows Terminal has a warning, but only if the user has not turned it off. With real AI output later, this is an arbitrary-command risk.
Fix: refuse Replace/Insert for `TERMINALS` (Copy-only ruling), or at least refuse Insert below and refuse payloads containing a newline.

**H4. A slow clipboard read leaks a worker that keeps the clipboard open → the restore after capture fails → user clipboard lost**
`clipboard_snapshot.rs:72-81` together with `clipboard_capture.rs:65-71`. On timeout the `clipboard-read` thread keeps going. It is still blocked in `GetClipboardData` (owner rendering), and later reads the remaining formats, all with the clipboard **open**. In capture, a text read slower than 500 ms leads to `owner.restore()`. Its `OpenClipboard` retries (200 ms) fail against our own leaked thread, so we log "could not be restored" and the user's clipboard ends up as the target's copy. Example: Excel rendering CF_UNICODETEXT for a large range.
The same leak also blocks every app's clipboard until the slow render finishes, and it makes the next `prepare()` return `ClipboardBusy`.
Fix: in capture, read the text with a longer budget, e.g. 1.5 s, since the snapshot is already safe. If that read fails, wait for the reader thread to finish (bounded) before restoring. Only then give up.
Also check `GlobalSize` against `MAX_BYTES` **before** `to_vec` (`clipboard_access.rs:60`, `clipboard_snapshot.rs:100-106`). Today a 1 GB image is copied into memory before the cap is applied.

## Medium

**M1. A stale `finish`/`end_work` can disarm and unblock a newer session**
`capture_flow.rs:170-174` calls `capture_key_guard::disarm()` and `end_work()` even when `seq` is not current. `paste_flow.rs:74` calls `end_work()` unconditionally. After the 5 s stuck-release (`hotkey_manager.rs:57-63`), a new session can start. When the old worker finishes, it removes the new session's hook and clears the new session's `busy_since`. Re-entrancy protection is then gone, and keys typed during the new capture reach the target.
Worst-case paste time can exceed 5 s: hide ≤2 s + keys 0.5 + ceiling 3 + grace. The comment "deadlines add up to ~4 s" (`hotkey_manager.rs:21`) is wrong.
Fix: `begin_work`/`on_press` return a generation token, and `end_work(token)` and disarm only act when the token matches.

**M2. Esc or close during `prepare` does not cancel the paste**
`paste_flow.rs:105-109`. The user clicks Replace and then presses Esc. `popup_dismiss` → `hide` hands the foreground to the target. The worker's `hide_popup` runs `hide` again (harmless), and then **pastes anyway**.
Fix: in the `hide_popup` closure, check that `CaptureState`/`PopupState` still carry `seq` and that the popup is visible. Otherwise abort and skip the paste.

**M3. TOCTOU on "still owner" before restore**
`clipboard_paste.rs:86-93` and `clipboard_capture.rs:68-69`. Ownership is checked, and only then is the clipboard opened (with up to 200 ms of retries). A copy by another app inside that window gets wiped by our `EmptyClipboard`. `render_all` already re-checks after opening.
Fix: re-check `owner_window()` (or the target pid) inside the open guard, before `EmptyClipboard`. For example, pass a predicate into `clipboard_snapshot::restore`.

**M4. The latency tool no longer measures the 2a gate**
`tools/measure-hotkey-latency.ps1:18,67-69,82`. "popup shown" and "first frame" now include the capture. In Notepad with no selection, UIA returns Empty, then Ctrl+C and the 400 ms COPY_WAIT run, so the result is ~450+ ms. `ShowWaitMs=500` is borderline, so the run can stop with "popup not in front". The "p95 < 200" gate line is then always red. The regexes still match.
Fix: also parse `popup visible .*visible_ms=` for the visibility gate, raise the default `ShowWaitMs` (~900), and report capture-inclusive latency separately.

**M5. The key guard's "self-disarm" only stops swallowing; the hook stays installed until `finish`**
`capture_key_guard.rs:88`. That is acceptable, but worst-case capture can exceed 3 s: a respawned UIA worker can take up to 2 s (`uia_worker_pool.rs:20`, waited on while holding the pool lock), plus 0.4 + 0.3 + 0.5 + 0.4 + 0.5 + 0.2 s. After 3 s the user's keys reach the target in the middle of a capture.
Fix: start the UIA worker eagerly at startup or after a replacement, outside the request path, and cap total capture time below 3 s. The orchestrator comment "~1.5 s" (`capture_orchestrator.rs:18`) is wrong.

**M6. Terminals skip UIA altogether**
`builtin_skip_lists.rs:49-54`: `ClipboardCtrlShiftC` bypasses UIA. Windows Terminal and conhost both expose TextPattern with selection. Ctrl+Shift+C with **no** selection may be passed through to the shell; whether WT or conhost turns it into ^C/SIGINT needs checking in the matrix.
Fix: for terminals try UIA first and use Ctrl+Shift+C only as the fallback.

**M7. Test gaps**
- No ACL test for `popup_apply`: neither "denied from other window" nor "allowed for popup". Acceptance criterion 5 asks for one. `lib.rs:167-181` covers only `popup_capture_state`.
- Pure logic with no unit tests: `capture_key_guard::should_swallow` (thread-local, easy to test), `clipboard_paste::paste_keys` (Alt+Enter ordering, Right), `escape_html` edge cases.

## Low
- **L1. Mojibake (double-encoded UTF-8) in `clipboard_access.rs`.** Line 35 has "10 Ă— 20 ms", line 67 "emptied â€”", and the test literal at line 182 "Xin chĂ o â€” …". The test no longer tests the intended Vietnamese text. Re-save as UTF-8.
- **L2. `unsafe` without its own `// SAFETY:` comment:** `process_info.rs:25` and `:92` (`Owned::new`), `message_only_window.rs:77` (`DispatchMessageW`). Consider `clippy::undocumented_unsafe_blocks = "deny"` in the workspace so the rule is enforced.
- **L3. Paste waits the full 3 s even when nothing was sent** (`clipboard_paste.rs:67-82`, when the target changed before send or `SendInput` failed). Restore at once instead; this also shortens the time the hotkey is ignored.
- **L4. `write_format` with empty bytes allocates 1 byte without initialising it** (`clipboard_access.rs:72`). `read_format` copies the `GlobalSize` slack, so restores carry slack bytes. Harmless for whitelisted formats, but the byte-compare test only compares two `GlobalSize` reads.
- **L5. Unbounded text:** UIA `GetText(-1)` (`uia_capture.rs:64`) and `CaptureView` send the selection and the result over IPC to `<pre>`. A cap of a few MB would protect the UI thread and WebView.
- **L6. Silent ignore:** hotkey presses during the ≤3.2 s paste wait are only logged. A user who sees nothing happen may think the app is broken.
- **L7. Insert below in web chat apps** (Slack/Teams/WhatsApp in Chrome/Edge) uses Enter and so sends the message. This follows the plan; record it in the matrix.
- **L8. `powershell.exe` is in `TERMINALS`**, so the delayed-paste tool only exercises the Ctrl+Shift+C capture path. Plain Ctrl+C capture is not covered by that tool.
- **L9. Stale docs:** `docs/system-architecture.md:20` still lists capture/UIA/clipboard/paste/input/caret as "(planned)".
- **L10. Exit during a pending paste:** quitting within the ≤3 s window leaves the clipboard with unrendered delayed formats, effectively empty. The plan's "quit waits for paste" is not wired yet; there is no quit path so far.

## Verified OK
- **Clipboard owner thread vs STATE.** `offer` and `restore` run on workers, and no lock is held across `EmptyClipboard`, which sends WM_DESTROYCLIPBOARD to our own owner thread. `render()` holds STATE only around `SetClipboardData`. `wait_while_for` releases the lock. No deadlock path found.
- **Delayed rendering.** The NULL return of `SetClipboardData(fmt, NULL)` is handled by checking `IsClipboardFormatAvailable`. `WM_RENDERFORMAT` writes without opening the clipboard. `WM_RENDERALLFORMATS` opens it and checks the owner. WM_DESTROYCLIPBOARD clears pending data and wakes the waiter.
- **Message loop.** `GetMessageW` -1 ends the loop. Opening the clipboard from a non-owner thread with the owner hwnd is valid. Exclusion tags are written in the same open session as the data.
- **Capture order** matches the plan: blocklist/elevated/password → UIA unless skip-listed → clipboard. Modifiers wait ≤300 ms, then masked key-ups (0xE8 before Alt/Win up). Snapshot comes before Ctrl+C. Ctrl+C is one `SendInput`. An unchanged sequence means no restore. Restore requires target ownership.
- **UIA pool.** Per-request reply channel. Timeout → worker dropped plus 60 s per-pid cool-down. MTA with balanced CoUninitialize. 200 ms connection and transaction timeouts.
- **Paste order** matches the plan: identity + snapshot while the popup is visible; on failure `popup-apply-failed` is sent with `{seq,outcome}` only and the popup stays. Hide runs on the main thread and restores the foreground before SW_HIDE. Keys must be up for ≤500 ms. Foreground and focus are checked before and after the single `SendInput`. Ceiling 3 s, grace 150 ms, and restore only while still owner.
- **Key guard.** Thread-local `Cell`s, so a re-entrant hook call cannot panic. Injected keys and modifiers pass. Releases of swallowed keys are swallowed. Disarm runs after activation on the same (main) thread.
- **Hide paths.** Hotkey toggle, Esc (`popup_dismiss`), close button/Alt+F4 (`CloseRequested`), failed show and paste all go through `popup_window::hide`, which clears `CaptureState`. A close during capture leads to `finish`, which sees no current session, so there is no activation, then disarm and `end_work`.
- **Watchdog steps** around show, activate, restore-focus, hide, webview-visibility and emit are kept. WebView2 hidden hints are set on show and hide.
- **Latency regexes** `popup shown .*outcome=` and `popup first frame .*latency_ms=` still match the tracing output (message first, then fields).
- **IPC contract.** The 4 commands are in `build.rs` and `capabilities/popup.json`. The TS wrappers match the serde casing (`replace`/`insertBelow`, camelCase `CaptureView`). Events carry only `seq`/state, with no user text. The UI renders text through Svelte interpolation (escaped).
- **Redaction.** User text stays in `SensitiveText`. Logs carry only lengths, enums and durations. `ClipboardSnapshot`'s Debug shows format ids and sizes only.
- **FFI.** `ffi_guard!` wraps the hook proc, owner wndproc, both `run_on_main_thread` closures, the global-shortcut handler, the `with_webview` closure and `CloseRequested`. Locks are `parking_lot`. All files are ≤199 LOC. No plan IDs or phase labels in code.

## Unresolved questions
1. H1: should the restore rule follow the plan ("restore unless the sequence is unchanged") or the slice-B ownership rule? The current mix loses data for UWP and NULL-owner writers.
2. Does Windows Terminal (current version) open the clipboard with a NULL owner, and does Ctrl+Shift+C with no selection pass ^C to the shell? Both need checking in the matrix.
3. Terminals (H3): what is the intended ruling? Copy-only for 2b, or paste allowed with single-line payloads only?
4. Should the 2a "<200 ms" gate now be read from `popup visible visible_ms` (the show is still non-activating), with capture-inclusive latency reported as a separate number?

Status: DONE_WITH_CONCERNS
Summary: Static review complete; 4 High (2 clipboard data-loss paths, flaky focus check after handoff, terminal paste can run commands), 7 Medium, 10 Low. No Critical.
Concerns/Blockers: Bash tool non-functional in this session, so fmt/clippy/test/pnpm checks and git diff were not run.

## Disposition (main session, 2026-10-22)

Quality gates were run in the main session (reviewer's Bash was broken): fmt, clippy
`-D warnings`, `cargo test --workspace` (app 21, core 5, platform 10), real-clipboard
`--ignored` 2/2, svelte-check 0 errors, vitest 10/10 — all pass after the fixes below.

- H1 fixed: "target's copy" = owner is the target, its Store-app content pid
  (`ApplicationFrameWindow` → `CoreWindow` child), a descendant (≤3 levels, one snapshot)
  or no window (NULL owner). Same matcher for UIA focus and delayed-render reader. Restore
  still requires the copy to be the target's (user decision: ownership rule), now checked
  with the clipboard open (M3). Answers Q1.
- H2 fixed: `is_in_front` polled up to 300 ms before offering the payload; re-checks around
  `SendInput` unchanged.
- H3 fixed per user ruling (2026-10-22): terminals are Copy-only (detected by window class
  `CASCADIA_HOSTING_WINDOW_CLASS` / `ConsoleWindowClass`, not exe — so the PowerShell-hosted
  delayed-paste tool stays a normal target). UI disables Replace/Insert; `apply` and
  `prepare` refuse too. Answers Q3.
- H4 fixed: active reader threads counted; restore waits ≤2 s for timed-out readers before
  opening; capture text read gets 1 s; `GlobalSize` checked against the remaining 64 MB
  budget before copying.
- M1 fixed: `WorkToken` per capture/paste run; late `finish`/`end_work` of a non-current run
  is a no-op (no disarm). Stuck limit 10 s; comments corrected.
- M2 fixed: the hide step checks the session is still open; closed meanwhile → paste
  cancelled.
- M3 fixed: `restore(snapshot, still_ours)` re-checks inside the open clipboard.
- M4 fixed: latency tool gates on `popup visible visible_ms`, reports ready latency
  separately, `ShowWaitMs` 900. Answers Q4.
- M5 fixed: UIA worker warmed at startup and respawned in the background after a timeout;
  requests never wait for a worker (none ready → clipboard). Key-guard safety window 5 s
  (> ~3.5 s worst-case capture).
- M6 fixed: terminals try UIA first, Ctrl+Shift+C only as fallback. Q2 stays for the matrix.
- M7 fixed: ACL tests for `popup_apply` (denied for other windows, allowed for popup);
  tests for `should_swallow`, `paste_keys`, `process_info`, terminal classes.
- L1 fixed (caused by a PowerShell ANSI re-save). L2 fixed. L3 fixed (immediate restore
  when nothing was sent). L4 fixed (`GMEM_ZEROINIT`). L5 partly: UIA text capped at 1M
  UTF-16 units per range; IPC/clipboard text cap left to phase 3 (token limits).
  L6, L10 accepted (UX/quit path later; L10 noted in matrix). L7 noted in matrix. L8
  resolved by class-based terminal detection. L9 fixed (`system-architecture.md`).
- File sizes: all ≤ 200 lines except `hotkey_manager.rs` (212, incl. tests).
- Post-review smoke (Notepad) found an extra issue the review could not: clipboard watcher
  `msrdc.exe` racing Ctrl+V; fixed with a settle wait (see gate report).
