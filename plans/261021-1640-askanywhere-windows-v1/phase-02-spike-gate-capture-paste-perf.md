---
phase: 2
title: "Spike gate: capture, paste, perf"
status: completed
priority: P1
effort: "6d"
dependencies: [1]
---

# Phase 2: Spike gate — capture, paste, perf

## Overview
Two timeboxed gates [RT-5]:
- **2a UI gate (1.5d)** — empty popup: RAM, hotkey→visible latency, focus handoff, Vietnamese IME. Decides Tauri vs Slint.
- **2b Capture gate (4.5d)** — real capture/paste platform code (kept, not throwaway) wired to a dummy transform (uppercase), Win11, 8 target apps, text + HTML clipboard content. Decides per-app support.

Out of scope here (moved to phase 8): Win10 pass, full mixed-DPI matrix, extra clipboard formats beyond the whitelist. Dropped: Win+V entry deletion, `TrySuspend` (MS docs advise not mixing with `MemoryUsageTargetLevel`).

## Requirements
- Functional (2b): hotkey → capture → popup near caret → "Replace"/"Insert" pastes transformed text into the original app; user clipboard restored safely.
- Non-functional: measured hotkey→visible p95, RAM (core + process tree), idle CPU, IME, focus success rate, clipboard-history leak behavior.

## Architecture

### Types (in `askanywhere-platform`) [RT-6]
```rust
enum CaptureStrategy { Auto, UiaOnly, ClipboardOnly, ClipboardCtrlShiftC }
enum CaptureResult { Selected { text: SensitiveText, method: CaptureMethod }, Empty, Unsupported(UnsupportedReason) }
enum PasteMode { Replace, InsertBelow { newline: NewlineKey }, AtCaret }
struct PastePayload { plain: SensitiveText, html: Option<SensitiveText> }
enum PasteOutcome { Pasted, TargetChanged, TargetUnavailable, ClipboardBusy, RefusedUnsafe }
struct TargetWindow { hwnd, pid, process_start_time, exe_name, focused_hwnd, elevated, session_interacted: bool } // identity = hwnd+pid+start time [RT-2]
trait TextCapture  { fn capture(&self, target: &TargetWindow, strategy: CaptureStrategy, req_id: u64) -> CaptureResult; }
trait TextPaster   { fn paste(&self, target: &TargetWindow, payload: PastePayload, mode: PasteMode) -> PasteOutcome; }
trait CaretLocator { fn locate(&self, target: &TargetWindow) -> ScreenRect; }
```
`windows/capture_orchestrator.rs` owns ordering UIA → clipboard per strategy (no per-app `if exe ==` inside clipboard code).

### Hotkey manager (single owner from here on) [RT-8]
`src-tauri/src/hotkey_manager.rs`: registration table (main + later per-command), **Pressed-only** filter (global-hotkey also emits Released), re-entrancy guard (ignore presses while `Capturing`/`Applying`), pause flag honored by every (re)register. Main hotkey `Ctrl+Alt+Space` via `tauri-plugin-global-shortcut` (RegisterHotKey).

### Capture flow (2b) [RT-1][RT-7][RT-12]
1. On hotkey: build `TargetWindow`; if focused UIA element `IsPassword` → `Unsupported(PasswordField)`; if exe in built-in blocklist → stop.
2. **UIA** (unless strategy/skip-list says no): request carries `req_id`; worker pool of 1 active + replaceable — if a call exceeds deadline, mark worker stuck, spawn fresh one, put process on 60 s UIA cool-down; set `IUIAutomation2` `ConnectionTimeout`/`TransactionTimeout` ≈ 200 ms; late results with stale `req_id` dropped. Built-in **skip-UIA list**: `chrome.exe`, `msedge.exe`, `Code.exe`, `Zalo.exe`, `Telegram.exe`, `olk.exe` (avoid accessibility-tree activation / VS Code screen-reader auto-mode). `Empty` from UIA → fall back to clipboard unless strategy `UiaOnly`.
3. **Clipboard fallback**:
   - wait for physical modifier release (≤300 ms); if still held inject key-ups, masking with `VK 0xE8` before Alt-up;
   - snapshot on worker with deadline (≤150 ms/format, ≤500 ms total); **whitelist** formats: `CF_UNICODETEXT`, `HTML Format`, `Rich Text Format`, `CF_DIB`/`CF_DIBV5`, `CF_HDROP`, `PNG`; other formats dropped on restore (documented degradation); if owner hung (`IsHungAppWindow(GetClipboardOwner())`) or deadline/64 MB cap hit → `Unsupported(ClipboardUnsafe)`;
   - inject Ctrl+C (Ctrl+Shift+C for `ClipboardCtrlShiftC`) as one `SendInput` array;
   - wait for sequence change (≤400 ms) **and** `GetClipboardOwner()` belongs to target pid **and** text present; otherwise treat as `Empty` and skip restore if sequence unchanged (keeps Excel copy mode);
   - restore snapshot (tagged no-history/no-cloud) only if sequence still equals the target's write.

### Popup show + focus [RT-2]
`SW_SHOWNOACTIVATE` + `WS_EX_NOACTIVATE` during capture → clear ex-style → `SetForegroundWindow(popup)` → **verify** `GetForegroundWindow()==popup` and WebView2 `GotFocus`. On failure retry once (`AllowSetForegroundWindow`/`AttachThreadInput`), else popup enters **"click to focus"** state (inert to keys, visible hint). Never use tao `set_focus()` Alt trick (triggers Office KeyTips).

### Paste flow (2b) [RT-1][RT-2]
1. Hide popup; wait until **all** physical keys up (≤500 ms, else abort `RefusedUnsafe`).
2. Re-check target identity (hwnd+pid+start time, elevation) → else `TargetUnavailable` (**clipboard untouched**, result stays in popup with Copy button).
3. **Fresh snapshot** (same whitelist/deadline). Snapshot fails → `ClipboardBusy`, clipboard untouched, offer Copy.
4. Write payload with **delayed rendering** (`SetClipboardData(fmt, NULL)`; serve in `WM_RENDERFORMAT`) tagged no-history/no-cloud.
5. `SetForegroundWindow(target)` → verify foreground + focus hwnd → single `SendInput` array (Right/newline/Ctrl+V as needed) → re-verify foreground after.
6. Restore after `WM_RENDERFORMAT` served + 150 ms grace, or hard ceiling 3 s; only if sequence number unchanged since our write; retry `OpenClipboard` 10× / 20 ms; final failure → toast "clipboard couldn't be restored".
7. Quit/update requests wait for paste-in-progress to finish. No on-disk clipboard journal (privacy; tiny window).

### Other
- Caret: `GetGUIThreadInfo.rcCaret` → UIA selection rect (non-skip apps) → `GetCursorPos`; basic clamp to `MonitorFromPoint` work area; per-monitor DPI v2 manifest.
- WebView2: `ICoreWebView2_19::MemoryUsageTargetLevel` LOW on hide, NORMAL on show.
- Clipboard-history leak: measure whether target's own Ctrl+C entry appears in Win+V / cloud; detect settings (`HKCU\Software\Microsoft\Clipboard\EnableClipboardHistory`, cloud sync policy) for phase 6 disclosure.

## Per-app failure rule [RT-5]
Each target app that fails 2b gets a ruling recorded in the gate report: **support** (green) / **degrade** (Copy-only or clipboard+notice, documented) / **stop** (escalate to user if Word, Chrome or Notepad fail — those are non-negotiable).

## Related Code Files
- Create: `crates/askanywhere-platform/src/{capture.rs,paste.rs,caret.rs,target_window.rs,platform_types.rs}`
- Create: `crates/askanywhere-platform/src/windows/{mod.rs,capture_orchestrator.rs,uia_capture.rs,uia_worker_pool.rs,clipboard_snapshot.rs,clipboard_capture.rs,clipboard_paste.rs,delayed_render_window.rs,keyboard_input.rs,foreground_window.rs,caret_locator.rs,builtin_skip_lists.rs}`
- Create: `src-tauri/src/{popup_window.rs,hotkey_manager.rs,capture_flow.rs}` (`capture_flow.rs` evolves into the real flow in phase 3)
- Create: `tools/measure-memory.ps1`, `tools/measure-idle-cpu.ps1`, `tools/delayed-paste-test-target/` (tiny Win32 app that reads clipboard 1 s after Ctrl+V)
- Create: `plans/261021-1640-askanywhere-windows-v1/reports/spike-gate-results-report.md`
- Modify: `docs/app-compatibility-matrix.md`, `src-tauri/build.rs` (new commands in AppManifest)

## Implementation Steps
**2a (1.5d)**
1. Hotkey manager (Pressed-only, re-entrancy, pause flag).
2. Popup non-activating show → activation verify → WebView2 focus; "click to focus" fallback.
3. WebView2 memory level toggle; instrument WM_HOTKEY → ShowWindow → first frame (rAF → IPC ping), durations only.
4. IME test in popup input: Unikey (Telex, VNI), EVKey, built-in Vietnamese Telex.
5. Measure RAM (idle 10 min, with/without LOW), idle CPU, startup. **UI decision.**

**2b (4.5d)**
6. Types + `TargetWindow` (incl. `GetProcessTimes`, elevation, IsPassword).
7. Keyboard input (single-array SendInput, modifier release, mask key).
8. Clipboard snapshot/restore (whitelist, deadlines, hung-owner check) + tests on real clipboard: text, HTML, DIB, HDROP byte-compare.
9. Clipboard capture (owner check) + delayed-render paste + restore rules.
10. UIA worker pool + capture + skip list.
11. Capture orchestrator.
12. Matrix on Win11: Word, Excel cell edit, Outlook (classic + new), Notepad, Chrome textarea/contenteditable, Zalo, Telegram, VS Code; plus Windows Terminal, Google Docs, elevated Notepad, delayed-paste test target. Record Win+V leak. **Per-app rulings.**

## 2b build slices (decided 2026-10-21)
Order = dependency order; each slice ends green (fmt, clippy -D warnings, tests).
- **A. Types + target + input** — `capture.rs`, `paste.rs`, `target_window.rs` (plain types,
  no traits until a 2nd impl/fake needs them); `windows/target_window_info.rs` (foreground →
  hwnd, pid, `GetProcessTimes` start, exe name, focus hwnd, elevated-vs-us, `ES_PASSWORD`;
  `still_same()` re-check); `keyboard_input.rs` (single-array `SendInput`, modifier release
  ≤300 ms + `0xE8` mask, all-keys-up wait); `capture_key_guard.rs` (low-level keyboard hook
  on the main thread from hotkey until popup activation: swallows physical non-modifier key
  presses so "1" never reaches the target; injected keys pass); `builtin_skip_lists.rs`
  (skip-UIA, blocklist, terminal → Ctrl+Shift+C); `caret_locator.rs` (`rcCaret` → cursor).
- **B. Clipboard** — `clipboard_snapshot.rs` (whitelist, worker thread + 500 ms deadline,
  hung-owner + 64 MB checks, restore tagged no-history/no-cloud); `clipboard_owner_window.rs`
  (message-only window on its own thread: owns our writes, serves `WM_RENDERFORMAT`, records
  whether the opener is the target pid, sees `WM_DESTROYCLIPBOARD`); `clipboard_capture.rs`;
  `clipboard_paste.rs`. Restore checks use clipboard *ownership* (owner pid/hwnd), not the
  sequence number (delayed rendering by Office may bump it). Real-clipboard byte-compare tests
  are `#[ignore]` (run manually: they touch the user's clipboard).
- **C. UIA** — `uia_worker_pool.rs` (1 MTA worker, per-request reply channel = stale results
  dropped, deadline → replace worker + 60 s per-pid cool-down), `uia_capture.rs` (focused
  element in target pid, `IsPassword`, TextPattern selection, 200 ms UIA timeouts).
- **D. `capture_orchestrator.rs`** — blocklist/elevated/password → UIA (unless skip) →
  clipboard per strategy.
- **E. App shell** — `capture_flow.rs` (session: target + capture result + uppercase dummy
  transform; capture on a worker; activate popup after capture), `paste_flow.rs` (identity +
  snapshot while popup visible → hide → keys up → delayed-render write → verify foreground →
  `SendInput` → restore); hotkey states Idle/Capturing/Open/Applying (presses ignored while
  Capturing/Applying, unless stuck > 5 s); commands `popup_capture_state`, `popup_apply`;
  spike UI: capture status, selected text, result, Replace / Insert below / Copy.
  Insert-below newline: Excel Alt+Enter, Zalo/Telegram Shift+Enter, else Enter.
- **F. Tools + docs** — `tools/delayed-paste-test-target.ps1` (WinForms box reading the
  clipboard 1 s after Ctrl+V), matrix doc + gate report 2b section; then manual matrix (user).

Deferred to phase 3: UIA selection rect for caret placement; forwarding keys typed during
capture into the popup (2b only drops them); re-showing the popup when a paste fails after
hide (2b logs + restores the clipboard).

## Success Criteria (gate)
- 2a:
  - [x] Hotkey→visible p95 <200 ms (50 warm runs); popup gains focus ≥50/50 incl. after clipboard-path capture and when user clicks during capture (fallback state shown otherwise). — p95 74.7 ms, 51/51 focus, click-during-show pass; after clipboard-path capture: pass in the 2b manual round (2026-10-22).
  - [x] IME works with Unikey, EVKey, built-in.
  - [x] Core <50 MB; total measured. Decision: **continue** (total ≤120 MB) / **tune** (≤2d) / **swap UI to Slint** (→ re-plan phases 3–7). — core 3.9 MB, total 9–26 MB → **continue with Tauri 2** (2026-10-21).
- 2b:
  - [x] Capture + Replace + Insert green or ruled in all 8 apps. — all support; terminals Copy-only, elevated targets unsupported (user manual round 2026-10-22).
  - [x] Clipboard restore byte-identical (whitelisted formats) in all 8 apps; delayed-paste target receives the result, not the old clipboard. — automated round trip + manual round pass.
  - [x] No stray side effects (DevTools, KeyTips, SIGINT, VS Code screen-reader mode).
  - [x] Typing "1" immediately after hotkey never reaches the target app.
  - [x] Win+V/cloud leak behavior recorded. — manual round pass; per-setting values not written down (re-record in phase 8 passes).

## Risk Assessment
- Some apps lose selection when deactivated → ruling degrade (Insert-at-caret / Copy).
- VS Code empty selection copies whole line → documented (`editor.emptySelectionClipboard`).
- Delayed rendering unsupported by some target (reads only immediate data) → fallback: immediate write + 3 s ceiling restore; recorded per app.
- Gate fails on UI → swap UI only; platform code reused; phases 3–7 re-planned (budgeted in plan buffer).
