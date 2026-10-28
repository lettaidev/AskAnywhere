# Platform crate production-readiness review (askanywhere-platform)

Date 2026-10-27 · Read-only static review · No cargo/pnpm run (per constraint)

## Scope
- Files: all 46 `.rs` in `crates/askanywhere-platform/{src,tests}` (~4.9k LOC), plus call sites in
  `src-tauri/src/{capture_flow,paste_flow,screen_capture_flow}.rs` and the core flush-before-replace path.
- Focus: unsafe/handles, ffi_guard coverage, clipboard snapshot/restore, keyboard injection, UIA pool, overlay, privacy.
- Scout: every `extern "system"` fn is guarded (hook_proc, both wndprocs, WinEvent, EnumWindows, WebView2 closure);
  logs are metadata-only; all HGLOBAL/HDC/HBITMAP/HBRUSH/token/snapshot handles are paired; COM objects drop before
  CoUninitialize; the overlay's `Window` drop guard destroys the topmost window on every path.

## Overall
The FFI hygiene is solid. I found no unsound unsafe, handle leak or double free. The real risk is in the
clipboard safety logic: several timing and identity assumptions can lose the user's clipboard, or paste or read
the wrong content, in common setups (RDP/VM consoles, Explorer as the target, Office, large screenshots).

## Critical
None.

## High
**H1. A copy that lands after the 400 ms window overwrites the user's clipboard and is never restored.** (PLAUSIBLE)
`clipboard_capture.rs:29,64-66`: if the sequence number does not change within `COPY_WAIT`, the code returns `Empty`
and stops watching. If the target copies later, its copy replaces the snapshot contents and nothing restores them.
Scenario: the target is mstsc, a Citrix client or vmconnect. UIA gets nothing from the remote bitmap, so the
clipboard fallback runs every time. The remote copy reaches the local clipboard through rdpclip after the network
round trip, which is often more than 400 ms. A busy Electron app or Excel with a large range can do the same.
Fix: after a timeout, keep a short watcher running in the background (about 2 s). If the sequence changes and the
owner belongs to the target, restore the snapshot. Or use a longer `COPY_WAIT` for known remote-client exes.

## Medium
**M1. `belongs_to_target` accepts descendants, so when the target is explorer.exe almost every app counts as the target.** (logic CONFIRMED, impact PLAUSIBLE)
`target_window_info.rs:108-111` checks up to 3 ancestor levels. Most user apps are children of explorer.exe, so
the check passes for nearly any process when the target is Explorer (rename box, address bar, search, desktop).
- Capture (`clipboard_capture.rs:86,103-106`): if another Explorer-launched app writes to the clipboard during
  capture, it is treated as the target's copy. Its content becomes the "selection" (and is sent to the AI), and the
  restore then overwrites that app's write.
- Paste (`clipboard_owner_window.rs:164,175-178`): an early reader launched from Explorer (mstsc with clipboard
  redirection, or a clipboard manager that ignores the exclusion tags) sets `target_read` during
  `WATCHERS_SETTLE`, before Ctrl+V is sent. `wait_for_target_read` returns at once, and the restore runs 150 ms
  later, racing the real paste. Explorer may then paste the old clipboard.
Fix: allow descendant matching only for known helper hosts (msedgewebview2, Electron and Chromium children), or
never when the target is the shell (explorer.exe). Alternatively, require that the descendant has no visible
top-level window of its own.

**M2. Restore gets only 200 ms to open the clipboard; on failure the snapshot is dropped and the user's clipboard is lost.** (PLAUSIBLE)
`clipboard_snapshot.rs:144` uses `access::open` (10 tries × 20 ms, `clipboard_access.rs:18-19`). After `ByTarget`
plus the 150 ms grace (`clipboard_paste.rs:119`), the target may still hold the clipboard open while it processes
the paste (Word or Outlook parsing CF_HTML, RDP sync). The open fails, `restore` returns false, and the user's
previous clipboard is replaced by the answer for good. Capture restore has the same budget.
Fix: give restore its own, longer open budget (for example 1–2 s of polling). The snapshot is already safe and no
keystrokes are pending, so waiting is cheap.

**M3. The snapshot counts large images twice (CF_DIB plus synthesized CF_DIBV5) against the 64 MiB cap.** (PLAUSIBLE)
`clipboard_access.rs:117-123` whitelists both CF_DIB and CF_DIBV5. EnumClipboardFormats also lists synthesized
formats, so `clipboard_snapshot.rs:118` reads the same image twice. A 4K 32-bpp screenshot is 33.2 MB as a DIB;
two copies plus a PNG of a few MB come to about 70 MB, over the 67.1 MB cap. The result is `TooLarge`, so capture
returns `ClipboardUnsafe` and Replace/Insert return `ClipboardBusy` whenever a recent 4K screenshot is on the
clipboard. It also doubles copy time against the 500 ms deadline.
Fix: keep only the first DIB variant enumerated (the original; synthesized formats are listed after it). The system
synthesizes the others again after restore.

**M4. After a 3 s timeout, the restore lets a slow target paste the user's previous clipboard.** (PLAUSIBLE; this restore behaviour is documented)
`clipboard_paste.rs:113-124`: on `TimedOut` the snapshot is restored. If the target (hung or busy, for example
Word on a large document) handles Ctrl+V later, it pastes the user's old clipboard, which may be a password,
instead of the answer. The outcome is still reported as `Pasted`.
Mitigation that keeps the documented design: if `IsHungAppWindow(target)` at the ceiling, keep waiting instead
of restoring. Also return a distinct "unconfirmed" outcome so the UI can warn.

## Low
**L1. A clipboard change between the snapshot and our write is overwritten, and the stale snapshot is restored.** (PLAUSIBLE)
In paste, the gap runs from `prepare` (`clipboard_paste.rs:41-56`) through hiding the popup, 500 ms of keys-up and
300 ms of front-wait, to `offer` (line 76). In capture, `before` is read after `take()` (`clipboard_capture.rs:43-51`).
Example: a password manager auto-clears the clipboard inside that gap. Our restore brings the secret back after its
timer has passed.
Fix: record `sequence()` together with the snapshot. Inside `offer` (with the clipboard open), abort or take a
new snapshot if it changed.

**L2. A slow owner-window start disables clipboard capture and paste until the app restarts.** (CONFIRMED)
`message_only_window.rs:15,35` waits 2 s for the window. On a timeout, `clipboard_owner_window.rs:59-62` caches
`None` in the `OnceLock` for good, and the window and thread created later leak.
Fix: do not cache failure (retry on the next `get`), or wait without a timeout.

**L3. Pixel copies are freed without zeroing on error paths.** (CONFIRMED path, unreachable today)
`screen_grab.rs:55`: `ScreenFrame::new` drops `bgra` unzeroed when the length check fails. `screen_grab.rs:107`:
the `?` drops a partial `out`. Both break the "pixel buffers zeroed before free" rule; wrap in `Zeroizing` before
the check or loop. Related: `ClipboardSnapshot` holds the user's clipboard images (CF_DIB/PNG) in a plain `Vec`.
The rule does not name it, but it is the same class of data.

**L4. A partial `SendInput` batch can leave a modifier logically held.** (PLAUSIBLE)
`keyboard_input.rs:73-77`: when `0 < sent < len`, callers treat it as "blocked" and return
(`clipboard_capture.rs:56-62`, `clipboard_paste.rs:94-112`). If the inserted prefix included a Ctrl or Shift
down, that key stays logically held.
Fix: on a partial send, inject key-ups for the batch's modifiers.

**L5. The UIA read is capped per range, not in total.** (CONFIRMED)
`uia_capture.rs:101-104`: `MAX_CHARS` applies to each range, but there is no cap across ranges, so a multi-cursor
selection can exceed the bound. Cap the running total.

## Positive observations (for calibrating risk)
- Overlay: one overlay at a time through a compare-and-swap; the `Window`/`ReleaseSlot` drop guards; a re-entrancy-safe
  thread-local `with()` borrow; cancel works before the window exists (atomic ordering checked); i16 coordinates
  handle negative positions; DIBs are zeroed after `GdiFlush`.
- Owner-window locks: no deadlock between `offer`/`restore` (lock not held across `EmptyClipboard`) and the owner
  thread's `lost()`.
- DPAPI and credential store: output blobs are freed with LocalFree/CredFree, and secret buffers are wiped. The core
  calls `sync_all` before the write-through `MoveFileExW`.

## Recommended actions
1. H1: watch for late copies after the timeout and restore.
2. M2: give restore a longer open budget.
3. M1: narrow descendant matching (shell targets).
4. M3: store only one DIB variant.
5. M4 and L1: check for a hung target at the ceiling; compare the sequence number before `offer`.
6. L2–L5.

## Metrics
Type coverage, test coverage and lint were not run (read-only constraint). Unit tests exist for the pure logic
(geometry, key guard decision, CF_HTML, keys); the clipboard, overlay and credential tests are ignored/interactive.

## Plan follow-ups
No plan file was given. No task-status changes recommended.

## Unresolved questions
- Is Explorer (rename box, address bar) a supported target? That decides how serious M1 is.
- Does quit or update wait for the paste work token? If not, a process exit during the up-to-3.5 s offer window never
  delivers WM_RENDERALLFORMATS, and the clipboard is left with empty delayed formats. Not verified at app level.
- Caret anchor (`caret_locator.rs`): for DPI-unaware targets, is `rcCaret` scaled before `ClientToScreen` on a
  PMv2 thread? Not verified, so not reported.
