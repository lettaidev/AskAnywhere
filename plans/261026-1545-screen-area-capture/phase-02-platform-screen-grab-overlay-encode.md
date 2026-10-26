# Phase 2 — Platform: screen grab, region overlay, WIC encode

Crate: `askanywhere-platform` (Windows under `src/windows/`). No product logic here: no
session, no settings, no hotkeys. Context: research report §3, `docs/code-standards.md` (FFI),
`message_only_window.rs` (thread + window class pattern), `uia_worker_pool.rs:112-137` (COM init pattern),
`foreground_window.rs` (activation fallback).

## Requirements
- Freeze-frame of the whole virtual screen (all monitors, physical px, negative origins) taken
  **before** any overlay window exists.
- Overlay: topmost, no taskbar button, covers the virtual screen, dimmed frozen frame, drag
  rectangle shows the undimmed frame + 2 px accent border, crosshair cursor. Esc, right-click,
  drag smaller than 8 px × (monitor DPI / 96) in either side, deactivation (Alt+Tab, Win+L),
  `cancel()`, or a 120 s safety timer → `None`. Mouse-up with a valid rect → `Some(rect)`.
- Every `extern "system"` body in `ffi_guard!`; every `unsafe` with `// SAFETY:`; files < ~200 LOC.
- Pixels are user data: `Zeroizing` buffers, redacted `Debug`, nothing logged but sizes/ms.

## Files
| Action | File |
|---|---|
| modify | `crates/askanywhere-platform/Cargo.toml` — windows features `Win32_Graphics_Imaging`, `Win32_System_Com_StructuredStorage`, `Win32_System_Variant`, `Win32_UI_HiDpi` (same `windows` 0.62 crate: no new crate, `deny.toml` untouched) |
| modify | `crates/askanywhere-platform/src/windows/mod.rs:3-32` (4 new `pub mod`s) |
| create | `src/windows/screen_grab.rs` — `ScreenRect`, `ScreenFrame`, thread DPI guard, `grab_virtual_screen()`, `ScreenFrame::crop` |
| create | `src/windows/screen_region_geometry.rs` — pure math: `normalize_drag`, `is_tiny`, `repaint_rect`, `dim_bgr` |
| create | `src/windows/screen_region_overlay.rs` — class/window/message loop/wndproc, `select_region`, `cancel` |
| create | `src/windows/screen_region_overlay_paint.rs` — two DIB sections (original, dimmed) + back buffer, `paint` |
| create | `src/windows/wic_image_encoder.rs` — `encode`, `encode_upload`, `encode_thumbnail` |

(`src/capture.rs` changes belong to phase 3, so the shell and its exhaustive matches change together.)

## Steps
1. **Thread DPI guard** (`screen_grab.rs`): `PerMonitorDpi` RAII — `SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)`,
   restore previous on drop. Needed because test binaries never run tao's `become_dpi_aware`
   (manifest has no DPI entry: `src-tauri/windows-app-manifest.xml`).
2. **Grab**: under the guard read `SM_XVIRTUALSCREEN/SM_YVIRTUALSCREEN/SM_CXVIRTUALSCREEN/SM_CYVIRTUALSCREEN`;
   `GetDC(None)` → `CreateCompatibleDC` → `CreateDIBSection` (32 bpp, top-down: negative height)
   → `BitBlt(.., x, y, SRCCOPY | CAPTUREBLT)` → copy bits into `Zeroizing<Vec<u8>>` → release
   all GDI objects (RAII wrappers or scoped cleanup). Error → `windows::core::Error` (shell maps
   to `screenUnavailable`). `ScreenFrame { origin, width, height, bgra }`, Debug = size only.
   `crop(rect)` clamps to bounds, copies rows (pure Rust, testable with a synthetic frame).
3. **Geometry** (pure, fully unit tested): `normalize_drag(a, b) -> ScreenRect` any direction;
   `is_tiny(rect, dpi)` (< 8 × dpi/96 px either side); `repaint_rect(old, new, border)` union
   inflated by the border; `dim_bgr(&mut [u8])` halves B,G,R (alpha ignored).
4. **Paint**: build once per overlay — original DIB + dimmed DIB (copy + `dim_bgr`) selected into
   memory DCs. `WM_PAINT`: for the invalid rect, blit dimmed → back buffer, blit original ∩
   selection → back buffer, draw border (`FrameRect` twice or a 2 px pen, accent color
   constant), blit back buffer → window. `WM_ERASEBKGND` → 1.
5. **Overlay window** (`screen_region_overlay.rs`):
   - Runs on the **calling thread** (shell's capture worker) with its own `GetMessageW` loop;
     returns when the window is destroyed. Class registered once (`OnceLock`), `IDC_CROSS`.
   - `CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, …, WS_POPUP)` at the frame's origin/size,
     `ShowWindow(SW_SHOW)`, `SetForegroundWindow` + `SetFocus`; on failure one retry with
     `AttachThreadInput` to the foreground thread (skip hung windows, same rule as
     `foreground_window.rs`). Clicking still activates it, so Esc then works.
   - Per-overlay state in a `thread_local!` `RefCell` (one overlay per thread; no raw
     `GWLP_USERDATA` pointer lifetimes).
   - Messages: `WM_LBUTTONDOWN` (start, `SetCapture`), `WM_MOUSEMOVE` (update, invalidate
     `repaint_rect`), `WM_LBUTTONUP` (`ReleaseCapture`; tiny → cancel, else result),
     `WM_RBUTTONDOWN` / `VK_ESCAPE` / `WM_CANCELMODE` / `WM_ACTIVATE(WA_INACTIVE)` after first
     activation / `WM_TIMER` (120 s) / `WM_CLOSE` → cancel; `WM_DPICHANGED` → return 0 (no
     resize: content is 1:1 physical pixels); `WM_SETCURSOR` → cross. Signed coords via
     `GET_X_LPARAM`-equivalent (`lparam as i16`). Result rect = client coords + frame origin.
   - Single overlay per process: `static OPEN: AtomicIsize` (hwnd). `cancel()` posts `WM_CLOSE`
     to it (any thread; no-op when 0). `select_region` waits ≤ 500 ms for a previous overlay to
     close, else returns `None`.
6. **WIC** (`wic_image_encoder.rs`; caller thread initialised for COM MTA — helper
   `ComScope` like `uia_worker_pool.rs:112-137`):
   - `encode(frame, max_long_side, format)`: `CreateBitmapFromMemory(GUID_WICPixelFormat32bppBGR)`
     → if larger, `CreateBitmapScaler(fit_long_side(..), HighQualityCubic)` → encoder on
     `SHCreateMemStream` → frame (JPEG: `ImageQuality` via `IPropertyBag2::Write`) →
     `WriteSource` → `Commit` → read stream into `Zeroizing<Vec<u8>>` → `SensitiveImage`.
   - `encode_upload(frame)`: PNG at `MAX_UPLOAD_LONG_SIDE`; if `len > max_raw_bytes()` → JPEG
     0.85 → JPEG 0.6 → `Err(EncodeError::TooLarge)`. `encode_thumbnail(frame)`: JPEG 0.8 at
     `THUMBNAIL_LONG_SIDE`. Log nothing here (shell logs sizes).

## Tests (`cargo test -p askanywhere-platform`)
- geometry: drag in all 4 directions; negative coords (monitor left/above primary); tiny at 96/144/192 dpi; repaint rect covers old+new+border; `dim_bgr` halves BGR, keeps length.
- crop: synthetic 4×3 frame with known pixels → exact rows; rect partly outside → clamped; fully outside → `None`.
- Debug of `ScreenFrame`: no pixel bytes.
- WIC (headless, MTA thread): 2000×1000 gradient → PNG signature `89 50 4E 47`, decoded size 1568×784 (decode via WIC in test); small 300×200 not upscaled; noise 1568×1568 with lowered test threshold → JPEG (`FF D8`); thumbnail ≤ 480 long side.
- `grab_virtual_screen` real call: `#[ignore]` (needs interactive desktop) — run manually; asserts size == virtual metrics.
- Overlay: no automated UI test; manual checklist in phase 5.

## Risks / rollback
| Risk | L×I | Mitigation |
|---|---|---|
| Overlay stuck topmost covering every monitor | L×H | Esc, right-click, deactivate, hotkey `cancel()`, 120 s timer; wndproc in `ffi_guard!` returning `DefWindowProc`-safe defaults; window destroyed on any panic path (drop guard) |
| Overlay not focused → Esc ignored | M×M | AttachThreadInput retry; right-click/click work without focus |
| Mixed-DPI coordinate mismatch | M×H | thread PMv2 context for grab + window; `WM_DPICHANGED` ignored; manual 100 %+150 % test |
| Memory spike (3 × 4K ≈ 100 MB ×2 for dimmed copy) | M×L | frames dropped (zeroized) right after crop/encode; only one overlay at a time |
| HDR washed out / DRM black / secure desktop fails | M×L | documented limits; grab error → `screenUnavailable` notice |
| CAPTUREBLT cursor flicker on some drivers | L×L | accepted (one blit) |
Rollback: new modules only + Cargo features; revert the commit (nothing else references them until phase 3).
