# Code review: phase 2 (platform: screen grab, region overlay, WIC encode)

Scope: `crates/askanywhere-platform/{Cargo.toml, src/windows/mod.rs}` + 9 new files under `src/windows/` (1194 LOC incl. tests). Static review only; fmt/clippy/tests were not re-run (the caller reports them green). The interactive overlay test was not run.

## Verdict
The code is solid overall. FFI hygiene matches the repo (every `extern "system"` is in `ffi_guard!`, every `unsafe` has `// SAFETY:`, `Debug` is redacted, files are under 200 LOC, and it reuses `activate_and_verify` and `wait_until`). The SeqCst ordering between `OPEN.store(hwnd)` and `CANCELLED.load` is correct. `finish` runs only once, there are no re-entrant borrows, and GDI objects are cleaned up correctly. I found one real race that breaks an acceptance criterion, one activation risk I have not verified, and two perf/resource gaps against the 4K acceptance criterion.

## High

**H1. A cancel that arrives before the overlay reserves its slot is lost.** `screen_region_overlay.rs:45-50, 83-89`
`cancel()` sets `CANCELLED=true` but posts nothing while `OPEN==0`/`RESERVED`. Then `select_region` unconditionally runs `CANCELLED.store(false)` after its CAS.
Scenario: the user presses Ctrl+Alt+Shift+Space twice quickly. The second press arrives during the grab (≤0.3 s, session already `Selecting`, per the plan's "Hotkey/Close → close (cancels the overlay)"). The main thread calls `cancel()` → the flag is set. The worker then calls `select_region` → the flag is reset → the overlay shows for a session that is already closed. The user has to Esc, and phase 3 discards the result. This breaks the acceptance criterion "second hotkey press: overlay gone, no popup". The same cancel happening between the CAS and the reset is also lost.
Related: the flag has no session identity, so a late `cancel()` from an old session can kill the next session's overlay.
Fix: make cancellation session-scoped. Either `select_region(frame, cancelled: &AtomicBool)` with the flag owned by the shell's session (set by close, checked before show and polled through the existing post), or an explicit `arm()` called by the shell when the session begins, with `select_region` no longer resetting the flag.

## Medium

**M1. `activated` is set on any `WA_ACTIVE`, including a thread-local, non-foreground activation, which can cancel the overlay right after it shows.** `screen_region_overlay_wndproc.rs:103-112`, `screen_region_overlay.rs:66-71`
`ShowWindow(SW_SHOW)` on the worker thread makes the overlay the thread's active window and sends `WA_ACTIVE`, so `activated=true`, even when the process lacks foreground rights. `activate_and_verify` then fails its first attempt and goes to the `AttachThreadInput` attach → `BringWindowToTop` → detach retry. Attaching or detaching input queues can move activation and send `WA_INACTIVE` to the overlay → `finish(None)`. The user sees a flash and then nothing. Not verified empirically.
Fix: treat the overlay as "activated" only when it really is foreground. Check `GetForegroundWindow()==hwnd` in the `WA_ACTIVE` branch, or set the flag from `select_region` after `activate_and_verify` returns `Activated`/`ActivatedAfterRetry`, plus on `WA_CLICKACTIVE`. Add a forced-retry case to the phase 5 manual checklist (e.g. tray path, or click another window during the grab).

**M2. Resident memory is 4× the virtual screen, not the plan's 2×.** `screen_region_overlay_paint.rs:27-43`
While the overlay is up, memory holds the frame (`Zeroizing`) plus three full-size DIBs (`original`, `dimmed`, `back`). On 3×4K that is about 4×100 MB = 400 MB, and the grab itself briefly needs 2× (`Canvas` + `to_vec`, `screen_grab.rs:132,156`).
If `CreateDIBSection` fails on a large or low-RAM setup, `select_region` logs a warning and returns `None`. That looks exactly like a user cancel (see L1): the hotkey does nothing visible.
Fix: drop the `original` DIB and draw the clear selection straight from `frame.bgra()` with `StretchDIBits`/`SetDIBitsToDevice` (source = frame memory) into `back`. Or let the grab hand its `Canvas` over instead of copying. At minimum, update the risk table.

**M3. Encoding repeats the expensive work, which puts the "popup within 500 ms of release at 4K" criterion at risk.** `wic_image_encoder.rs:64-88, 104-124`
Each `encode()` call re-runs `CreateBitmapFromMemory` (a full copy of the crop) and a HighQualityCubic scale from full resolution. The worst case is 4 scales: PNG, JPEG 0.85, JPEG 0.6, then the thumbnail. On top of that, `encode_upload` and `encode_thumbnail` each run `CoInitializeEx`/`CoUninitialize`.
Fix: scale once (`CreateBitmapFromSource(scaler, WICBitmapCacheOnLoad)`) and reuse the result for every attempt. Make the thumbnail from the scaled upload bitmap (≤1568 → 480). Use one `ComScope` for both outputs (e.g. `encode_screen_area(frame) -> (upload, thumbnail)`). Measure in phase 5.

**M4. The plan's panic mitigation "window destroyed on any panic path (drop guard)" is not implemented.** `screen_region_overlay.rs:56-79, 138-151`
Only the normal end of the pump destroys the window. A panic between `create_window` and the pump would leave a topmost window with no message pump over every monitor, plus the TLS `Overlay` holding three frame-sized DIBs, until the thread exits (or forever, if phase 3 catches the panic on a long-lived worker). Separately, a panic inside the `WM_DESTROY` arm is swallowed by `ffi_guard` (returns 0), so `PostQuitMessage` never runs. `GetMessageW` then blocks forever and `OPEN` stays `RESERVED`, so every later `select_region` gives up after 500 ms and the feature is dead until restart.
All of this is unlikely, since the current code paths have almost no panic sources. Still, it is a stated requirement.
Fix: add one guard struct created after `install` whose `Drop` destroys the window if `IsWindow`, calls `take_result()`, and resets `OPEN`.

## Low

- **L1.** `select_region` returns `None` both for user cancel and for "overlay could not be made" (canvas/class/window failure; `screen_region_overlay.rs:53-59`). The shell cannot show `screenUnavailable` for a failure, so the user sees nothing happen. This matches the documented contract, but consider `Result<Option<ScreenRect>, Error>` before phase 3 binds to it.
- **L2.** `is_tiny` uses `GetDpiForWindow` (`wndproc.rs:97`). For a window spanning every monitor, that returns the DPI of the window's home monitor, not the monitor where the drag happened. On a mixed 100/150% setup the threshold is 8 vs 12 px on the wrong screen, which deviates from the spec "monitor DPI". Fix: `MonitorFromPoint(rect centre)` + `GetDpiForMonitor` (`Win32_UI_HiDpi` is already enabled).
- **L3.** `Canvas::drop` zeroizes the bits before any GDI call (`gdi_dib_canvas.rs:76-77`). A still-batched blit into that DIB could rewrite pixels after the zeroize, and the next call (`SelectObject`) flushes it. In practice `EndPaint`/`GdiFlush`/`DeleteObject(brush)` flush first. Put `GdiFlush()` first in `drop` so the zeroize guarantee does not depend on the caller.
- **L4.** `REGISTERED: OnceLock<bool>` caches a failed `RegisterClassExW` for the life of the process (`overlay.rs:102-120`). One transient failure disables the feature until restart. Cache only success.
- **L5.** If the pump ends abnormally (`GetMessageW` -1, or a foreign `WM_QUIT`), the cleanup `DestroyWindow` triggers `WM_DESTROY` → `PostQuitMessage`. That leaves a `WM_QUIT` pending on the worker thread, so the next overlay on the same thread exits immediately (`overlay.rs:146-150`). Drain it with `PeekMessageW(.., WM_QUIT, WM_QUIT, PM_REMOVE)` after the cleanup destroy.
- **L6.** On the `IStream_Read` error path, `bytes` (a partly read encoded image) is dropped without zeroizing (`wic_image_encoder.rs:149-150`). Wrap it in `Zeroizing` when allocating. The un-zeroed WIC and memory-stream internals are documented in the module header, which is acceptable.
- **L7.** Weak tests:
  - Nothing checks that `ImageQuality` takes effect: if the property-bag write were a no-op, every test would still pass. Add `len(Jpeg 0.6) < len(Jpeg 0.85)`.
  - `EncodeError::TooLarge` has no test.
  - The ignored grab test compares the frame against the same metrics under the same DPI context, so it proves nothing about physical-pixel correctness. Mixed-DPI correctness depends on the phase 5 manual check.
- **L8.** `cancel()` can post `WM_CLOSE` to an HWND that was just destroyed, between its `OPEN.load` and `PostMessageW` (`overlay.rs:85-88`). This is harmless unless the handle has been recycled. The `WM_DESTROY` CAS to `RESERVED` keeps the window very small; acceptable.
- **L9.** The `SetTimer` result is ignored (`overlay.rs:69`). If it fails, there is no 120 s safety net. Trivial.

## Requirements and tests checklist (phase file)
- Grab before overlay, PMv2 guard, virtual metrics, top-down 32 bpp DIB, `SRCCOPY|CAPTUREBLT`, `GdiFlush` before reading, `ReleaseDC`, zeroized `Canvas` and frame: met.
- Geometry functions plus all specified tests (4 directions, negative coordinates, tiny at 96/144/192, repaint, dim, crop exact/clamped/none, redacted `Debug`): met.
- Overlay:
  - Met: topmost toolwindow popup at the virtual origin, crosshair (class cursor, equivalent to `WM_SETCURSOR`), back-buffered paint, `WM_ERASEBKGND`→1, signed lparam, `SetCapture`/`ReleaseCapture`, Esc / right-click / tiny / `WM_CANCELMODE` / `WM_CLOSE` / timer / `WM_DPICHANGED`→0, single-overlay `OPEN`, 500 ms wait, `AttachThreadInput` retry via `activate_and_verify`.
  - Gaps: H1 (lost cancel), M1 (deactivate semantics), M4 (panic drop guard).
- WIC:
  - Met: 32bppBGR → optional scale → 24bppBGR via `SetPixelFormat`/`WriteSource` (Win8+ converts in `WriteSource`; the round-trip tests decode it), `ImageQuality` written as `VT_R4` via `PROPBAG2.pstrName` (matches the MS sample), PNG → JPEG 0.85 → 0.6 → `TooLarge`, thumbnail JPEG 0.8 at 480, `ComScope` balanced on S_OK/S_FALSE and skipped on RPC_E_CHANGED_MODE, all COM objects dropped before uninit.
  - Gap: M3 (performance).
- Privacy: no pixel data reaches `tracing`/`Debug`/`Display`. `EncodeError` displays only the HRESULT text.
- Regression: none found. `mod.rs` and Cargo changes are additive, the `windows` crate is unchanged, and there is no new dependency.

## Unresolved questions
1. Does `WA_INACTIVE` reach the overlay on the `activate_and_verify` attach/detach retry path (M1)? This needs a manual check with the foreground lock forced.
2. Does Win+L send `WA_INACTIVE` to the foreground window? If not, the overlay survives a lock (it is still cancellable after unlock). This is listed in the requirements but unverified.
3. Which thread does phase 3 run `select_region` on: a dedicated one-shot thread or a reused worker? This decides how much L5 and M4 matter.
4. Is the 4× memory figure (M2) acceptable to the user for 3×4K / 8K setups, or should one copy be removed now?

Status: DONE_WITH_CONCERNS
Summary: Phase 2 is mostly correct and follows repo FFI/redaction patterns. One real cancel race (H1) breaks the "second hotkey press cancels" criterion, and the activation semantics (M1) could cancel the overlay instantly on the retry path.
Concerns/Blockers: Fix H1 before phase 3 binds to `select_region`/`cancel` (an API change is cheaper now). M1 needs a manual check. M2/M3 put the 4K 500 ms criterion and memory at risk.
