---
title: "Screen area capture: ask about a region of the screen"
description: "Own hotkey (Ctrl+Alt+Shift+Space) + tray item → native freeze-frame overlay → region image (memory only) → popup with thumbnail; commands/prompts sent as image input; Copy + Insert."
status: in-progress
priority: P2
effort: 6.5d
branch: main
tags: [feature, capture, vision, win32, providers, popup]
created: 2026-10-26
---

# Screen area capture

User drags a rectangle on a frozen, dimmed copy of the screen; the region becomes the popup's
input (instead of a text selection). Research: `../reports/research-261026-1545-screen-area-capture-report.md`.

## Decisions (user, fixed)
Own hotkey (default Ctrl+Alt+Shift+Space, Settings → General, same register/pause/uniqueness rules) +
tray "Capture screen area"; native Win32 overlay in platform; freeze-frame of all monitors
before the overlay; Esc / right-click / drag < ~8 px cancels; image in memory only, never on
disk or in logs (`SensitiveImage`); long side ≤ 1568 px, PNG (JPEG if large) via WIC; ≤ 5 MB
base64; image part in `ChatMessage`; text-only bodies byte-identical; non-vision models: send
anyway, classify `imageNotSupported`; popup thumbnail; Copy + Insert (at caret), no Replace;
history records prompt + answer + "Screen area" marker, never the image.

## Planner decisions (reasoning in phase files; flag if you disagree)
1. **Blocked foreground app → refused** like the main hotkey: popup shows the existing
   "never reads from password managers" notice, no grab, no overlay (privacy-consistent).
   Only the foreground app is checked; the privacy statement says the region captures
   whatever is visible.
2. **Enter = Copy** on screen sessions (Replace blocked → view falls back to Copy); Insert =
   Ctrl+Enter / button, pastes at the caret of the app that was in front (existing
   nothing-selected path).
3. **All enabled commands** run on images (instructions say "the text"; the image system
   prompt maps "the text" to the image content). No per-command image flag (YAGNI).
4. **Session**: new `SessionState::Selecting` (overlay up). Hotkey/Close → close (cancels the
   overlay); everything else ignored. Work token is held only for the screen grab (≤ ~0.3 s),
   not while the user drags, so the 10 s stuck rule never fires on a slow drag. Popup is
   not shown until a region is chosen; cancel = nothing shown, session ended.
5. **No new IPC command**: thumbnail rides in `session_view` (popup only, already granted);
   `hotkey_set` gains optional `slot: "main" | "screen"` (settings only, already granted).
   ACL tests unchanged; `build.rs` unchanged.
6. **CSP** `img-src 'self' data:` (csp + devCsp): narrowest workable; AI output can never
   produce `<img>` (both sanitizers drop images).
7. Tray trigger: no paste target (foreground is the taskbar) → Copy-only; 250 ms delay before
   the grab so the closing tray menu is not in the frame. Works while paused (explicit click).

## Data flow
```
Ctrl+Alt+Shift+Space / tray ─► HotkeyManager.on_press → Open(token)   [main]
  ─► screen_capture_flow::start: ui_ready? target = foreground (tray: none), rule
     blocked → popup with Blocked notice (no grab)                                  [main]
     popup_window::reserve(seq, previous=target) ; SessionStore.begin(Selecting)
  ─► worker "screen-capture": SetThreadDpiAwareness(PMv2) → screen_grab (BitBlt)  → end_work(token)
     → screen_region_overlay::select_region(frame, &request) (own msg loop) → cropped area | cancelled | error
     None → main: close_session(seq, Close)  → hide path, focus back to target
     Some → crop → wic_image_encoder: upload (≤1568, PNG|JPEG ≤ 3.75 MiB raw) + thumb (≤480, JPEG)
            frame zeroized/dropped
  ─► main: store_screen_capture(seq) (false = cancelled meanwhile → drop)
     → popup_window::show_reserved(seq, cursor) → activate(seq)
  ─► popup: session_view → image (thumbnail data URL) → command / prompt
  ─► runs: image_prompt_builder → ChatMessage{text, image: Arc<SensitiveImage>}
  ─► protocol body (OpenAI content array / Anthropic image+text blocks) → provider
  ─► answer → Copy | Insert (paste at caret, existing path) ; history: prompt+answer+screen_area
```

## Phases
| # | Phase | Effort | Status | Depends on |
|---|---|---|---|---|
| 1 | [Core: image type, bodies, image prompt, error class, state, history marker, settings field](phase-01-core-image-request-path.md) | 1d | done (review fixes applied) | — |
| 2 | [Platform: screen grab, region overlay, WIC encode](phase-02-platform-screen-grab-overlay-encode.md) | 2d | done (review fixes applied) | 1 (`SensitiveImage` only) |
| 3 | [Shell: hotkey slot, tray, capture flow, session, apply, history](phase-03-shell-hotkey-flow-session.md) | 1.5d | done (review fixes applied) | 1, 2 |
| 4 | [UI: thumbnail, actions, settings hotkey, i18n, CSP](phase-04-ui-thumbnail-settings-i18n-csp.md) | 1d | done (review fixes applied) | 3 (view + IPC contract) |
| 5 | [Verification + docs](phase-05-verification-and-docs.md) | 1d | automated + docs done; manual checklist pending | 1–4 |

Phase 2 may start once `sensitive_image.rs` (phase 1 step 2) is merged; it is the only
parallel pair (core vs platform files, disjoint). File ownership is per crate/folder (1 = core
incl. `settings_schema`, 2 = platform `windows/*` + Cargo.toml, 3 = src-tauri + platform
`capture.rs` (contract changes with its matches), 4 = ui + `tauri.conf.json`, 5 = docs, canary
test/script). Sequential exceptions: phase 1 makes only the mechanical `ChatMessage::text`
change in the canary test; phase 5 may add observed error fixtures to `provider_error_tests.rs`.

## Contracts
- Core: `SensitiveImage` (media type, w, h, zeroized bytes; `Debug` = `<image png 1280x720 bytes=N>`);
  `ChatMessage.image: Option<Arc<SensitiveImage>>` (+ `ChatMessage::text`); `HttpErrorClass::ImageNotSupported` →
  `"imageNotSupported"`; `SessionState::Selecting`; `HistoryEntry.screen_area` (serde default, skipped when false).
- Platform: `CaptureResult::ScreenArea(ScreenImage { upload, thumbnail })`;
  `UnsupportedReason::ScreenUnavailable`; `screen_grab`, `screen_region_overlay::{select_region, RegionRequest}` (per-session cancel), `wic_image_encoder::encode_area` (upload + thumbnail).
- Settings: `screen_hotkey: Option<String>` (None = Ctrl+Alt+Shift+Space), no schema bump.
- IPC (additive): `SessionView.image: string|null`, `capture: "screen"`, `state: "selecting"`,
  `replaceBlocked: "screenArea"`; `GeneralView.screenHotkey/screenHotkeyDefault/screenHotkeyActive`;
  `hotkey_set(hotkey, slot?)`; history views `screenArea: bool`.

## Acceptance criteria
- Ctrl+Alt+Shift+Space (and tray item) freezes all monitors, dims them, drag shows clear area + border;
  release opens the popup near the cursor with a thumbnail within 500 ms of release (4K, debug log `screen area captured`).
- Esc, right-click, drag < 8 px, Alt+Tab, second hotkey press: overlay gone, no popup, focus
  back to the previous app, hotkeys work at once.
- Mixed DPI (100 % + 150 %) and a monitor left of/above primary: crop matches the dragged pixels exactly.
- Overlay never in the image; image never on disk (history file, logs, temp) — canary scan clean.
- Vision model (OpenAI/Claude/Gemini): command, prompt, Regenerate, follow-up all answer about the image.
- Non-vision model (DeepSeek text): popup shows "This model can't read images — pick another model".
- Copy works everywhere; Insert pastes at the caret (Notepad); terminal/elevated/no target/tray → Copy only; Replace never offered.
- Password manager in front → blocked notice, no overlay. Pause → Ctrl+Alt+Shift+Space unregistered.
- Settings: change screen hotkey (register-before-release, "already used", paused = stored,
  conflicts with main/command hotkeys refused both ways); import keeps it only if it registers.
- Existing tests unchanged and green; text-only request bodies byte-identical (golden tests).
- Gates: cargo fmt/clippy/test, cargo deny, svelte-check, vitest, `pnpm tauri build` (release CSP).

## Out of scope
OCR, annotation, saving to file, window/scrolling capture, per-model vision flag, image in
command hotkeys, multiple images per session.

## Resolved with user (2026-10-26)
1. Enter = Copy on screen sessions; Insert via Ctrl+Enter / button.
2. Tray item keeps working while paused.
3. Default screen hotkey = Ctrl+Alt+Shift+Space (was Ctrl+Alt+S: AltGr+S clash on e.g. Polish layout).
4. No app name in screen-session system prompts (captured region may be another app).
5. Image error: Provider settings button only when one model is set up (with several, picker + Retry keep the area).

## Unresolved questions
1. Exact Ollama/DeepSeek non-vision error wording unverified — confirm in phase 5 real-app check.

## Result (2026-10-26)
Commits: 34c1bd8 core, 5c56b5b platform, faa5f6f shell, c7f29fa UI; phase 5 tests + docs pending commit.

Automated (all green):
- `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo deny check`.
- `cargo test --workspace`: core 146, platform 32 (+4 interactive ignored), shell 76, privacy canary 1 (now with an image: raw + base64 never on disk).
- `pnpm -C ui check` 0/0, `pnpm -C ui test` 41.
- `pnpm tauri build`: release + NSIS installer 4.4 MB (< 15 MB).
- `tools/privacy-canary-scan.ps1 -Images`: flags image data URLs / PNG/JPEG base64 (checked on a planted file).
- Interactive overlay test run by hand: drag returns the area, Esc cancels.

Not run yet (manual checklist in phase-05): release-build thumbnail under release CSP, multi-monitor / mixed DPI, Win+L, pause, password manager, Settings hotkey conflicts + import, vision model end to end, non-vision error wording (Ollama/DeepSeek), Insert in Notepad/Excel, canary scan after a real capture, no new temp files.
