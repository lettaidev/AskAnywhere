# Spike Gate Results — Phase 2

Machine: Windows 11 Pro 10.0.26300, 16 logical cores. Build: release (`pnpm tauri build`),
installer 1.51 MB. Final 2a run: 2026-10-21 23:07–23:19, build with native title bar + watchdog.

## Gate 2a — UI (Tauri vs Slint)

Criteria from `phase-02-spike-gate-capture-paste-perf.md` (Success Criteria, 2a).

| Metric | Target | Result (final build) | Status |
|---|---|---|---|
| Hotkey → first frame, 50 warm runs | p95 < 200 ms | run of 51: p50 52.9 / **p95 74.7** / max 82.7 ms (earlier build: p95 79.6) | ✅ |
| Cold first show (popup hidden ≥ 10 min) | — | **51.2 ms** (hidden 23:06:54 → shown 23:17:04) | ✅ |
| Popup gains focus | ≥ 50/50 | `Activated` 51/51 (no retry), webview focused at first frame 51/51 | ✅ |
| Focus when user clicks during capture | fallback shown | user test: pass | ✅ |
| Focus after clipboard-path capture | ≥ 50/50 | needs capture code | ⏳ 2b |
| Vietnamese IME (Unikey Telex/VNI, EVKey, built-in Telex) | works | user test: no lost/duplicated chars, accents correct | ✅ |
| Core RAM (private WS) | < 50 MB | 3.9 MB idle, 3.9 MB right after 51 runs | ✅ |
| Total RAM incl. WebView2 (private WS, 7 procs) | measured; continue if ≤ 120 MB | 9.1 MB idle 1 min · 26.2 MB idle 10 min · 11.4 MB after runs; **98.6 MB without hidden-state hints** | ✅ |
| Total commit (tree) | info | 189–199 MB | ℹ️ |
| Idle CPU (tree, 60 s) | ~0 | 0.078 % of one core idle, 0.182 % just after runs (core 0.026 %, incl. 2 s watchdog heartbeat); after review fixes: core 0.000 %, tree 0.026 % (0.73 % in the first ~75 s after launch while WebView2 settles) | ✅ |
| Startup (`run()` → popup page mounted, hidden) | < 1 s | 299–366 ms (10 launches) | ✅ |
| No main-thread hang in normal use | none | user rounds 2–3: no freeze; 0 watchdog warnings in the log | ✅ |

Notes:
- Hidden-state hints = WebView2 `IsVisible=false` + `MemoryUsageTargetLevel=LOW` while
  hidden. Without `IsVisible=false` the renderer kept compositing (1.2 % of one core).
- Latency is measured in-app from the hotkey handler to the 2nd `requestAnimationFrame`
  (IPC report). Not included: keyboard → `WM_HOTKEY` delivery and the final DWM present
  (≈ 1 frame, 16 ms). Even +30 ms keeps p95 far under 200 ms.
- Keystroke script now sends the hotkey only while Notepad is in front and Esc only while
  the popup is in front (stops otherwise); no key reached another window.
- Private WS at memory level LOW is trimmed, not freed: commit (~190 MB, mostly the
  WebView2 GPU/browser processes) is what can page back in. Task Manager's "Memory" column
  shows private WS.

### Manual test rounds (2026-10-21)

- **Native title bar + maximize** (fixed, verified by window probe): tao keeps `WS_CAPTION`/
  `WS_SYSMENU`/min/max boxes on undecorated windows and strips the caption in
  `WM_NCCALCSIZE`. The frame from window creation kept the caption (client 291 px of 320)
  because the popup is shown with raw `ShowWindow`, never tao's show. Looked intermittent:
  each fresh start had it until a maximize/restore or DPI change recomputed the frame.
  `maximizable`/`minimizable: false` → no max/min boxes (Win+Up, caption buttons, system menu).
- **Title bar** (user decision, round 2): standard native title bar (`decorations: true`;
  icon, title, close = hide). Supported tao path, so no frame workaround is needed. User
  round 3: always visible incl. first launch; drag works; Win+Up / double-click don't maximize.
- **Esc** (changed per user): always hides at once, also mid IME composition; no two-stage Esc.
- **"App closes" (round 1)**: Windows logged Application Hang 1002 ("stopped interacting
  with Windows and was closed") twice, 22:24 and 22:26. Not reproduced via external window
  messages or keystroke runs; hang dumps are admin-only. Added `main_thread_watchdog`
  (2 s heartbeat; logs `main thread not responding step=…` after 4 s) + `popup hidden` log
  line. Round 2: the 22:44 "hang" came 2 s after a normal hide and the user confirmed ending
  the app themselves. Likely mechanism: ending the app sends WM_CLOSE, the popup hides
  instead (Alt+F4 design), and Windows force-ends it and records a hang.

### Remaining risks (2a)

1. **Focus after clipboard-path capture** not yet measured — needs 2b capture; criterion
   stays open until then.
2. **Round-1 hang events (22:24, 22:26)** not explained with certainty (likely the same
   app-end path as 22:44). Watchdog stays in to catch a real one.
3. **Ending the app from Task Manager is logged as a hang** because the popup refuses
   WM_CLOSE. Real Quit comes with the tray (phase 7); revisit then.
4. **Memory while the popup is visible / streaming** not measured (empty spike UI only).
   Re-measure in phase 3 with the real popup.
5. **Commit ~190–200 MB** stays reserved while hidden (private WS small). Not a gate; watch
   on the phase 8 low-end VM run.
6. **Single machine** (16-core Win11 26300). Low-end numbers come in phase 8.

**UI decision: continue with Tauri 2** (gate rule "continue: total ≤ 120 MB"). Every
measured 2a criterion passes with a wide margin: p95 75 ms vs 200 ms, total private WS
9–26 MB vs 120 MB (98.6 MB even without the hidden-state hints), core 3.9 MB vs 50 MB,
idle CPU ~0, IME and focus pass. A Slint swap would re-plan phases 3–7 for no measured
gain. No tune step needed.

## Gate 2b — Capture / paste

Status: **passed 2026-10-22**. Code done (slices A–F of the phase file) + code review fixes
(4 High, 7 Medium; `reports/from-code-reviewer-to-main-gate-2b-capture-paste-review-report.md`),
automated checks green, manual app matrix passed (user). Terminals are Copy-only (user ruling
2026-10-22). Dummy transform = uppercase (+ bold HTML copy so rich targets show HTML paste).

### Manual round (user, 2026-10-22)

All rows of `docs/app-compatibility-matrix.md` pass: capture, Replace, Insert below,
clipboard restore and focus return in Word, Excel, Outlook classic/new, Notepad, Chrome,
Edge, Zalo, Telegram, VS Code, Google Docs, delayed-paste target; Windows Terminal Copy-only
with no ^C; elevated Notepad refused with a message. Typing guard (`1` right after the
hotkey) and side-effect checks pass. Per-app log timings and Win+V per-setting values were
not written down.

**Rulings:** every app **support**; terminals support as Copy-only; elevated targets
unsupported (by design). No app needs degrade/stop → phase 3 unblocked.

### Automated checks (2026-10-22)

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, `cargo test --workspace` | pass (app shell 21, core 5, platform 10) |
| Real-clipboard round trip (`--ignored`): text + HTML + DIB + HDROP snapshot → restore → byte-identical | pass |
| Delayed render: payload served on `WM_RENDERFORMAT`; reader in target pid detected, other readers not | pass |
| svelte-check, vitest | 0 errors; 10/10 |
| Release build + startup | installer 1.56 MB; startup 331–428 ms; memory with UIA warmed: core 3.6 MB, total 16.9 MB |
| Notepad smoke (scripted keys) | capture via UIA 5–68 ms, popup visible 6–17 ms, ready 90–160 ms, activation 1st try; Replace → `HELLO SMOKE TEST`, payload read by Notepad, clipboard restored unchanged, paste 273 ms. Empty selection → Ctrl+C copies nothing → no restore (clipboard untouched) |

Finding (fixed): `msrdc.exe` (Remote Desktop / WSLg clipboard sync) reads every new clipboard
item at once and ignores the monitor-exclusion tag. Our Ctrl+V landed while it held the
clipboard open, so Notepad's paste failed silently (payload never read; 3 s restore
ceiling). Proven by probes: immediate data, tags, HTML and delayed rendering all paste fine
with a 200 ms gap. Fix: after offering the payload wait 100 ms, then ≤ 300 ms until no app
holds the clipboard open, then Ctrl+V. Log now names readers (`paste payload read …
reader_exe`). Not testable by script: the typing guard (scripted keys are "injected" and
pass by design) — needs a real keypress in the manual round.

### Manual test procedure (per app in `docs/app-compatibility-matrix.md`)

1. Put text on the clipboard first (e.g. copy the word `CANARY` somewhere).
2. In the app, select a few words (include Vietnamese, e.g. `xin chào`) → Ctrl+Alt+Space.
   Popup shows "Selection read via …", the selection and the UPPERCASE result.
3. Replace → selection replaced by the uppercase text (bold where the app takes HTML).
4. Again with Insert below → result on a new line under the selection; the original stays.
5. After each paste: Ctrl+V somewhere neutral → must paste `CANARY` (clipboard restored).
6. Typing guard: select text, press Ctrl+Alt+Space and immediately type `1` → the `1` must
   not appear in the app (selection intact).
7. Watch for side effects: DevTools opening, Office KeyTips/menu letters, terminal ^C,
   VS Code "screen reader optimized" prompt, chat message sent by Insert below.
8. Win+V (if history on): note whether the selected text or the result appears.
9. Log lines to copy into the matrix: `selection captured … status detail capture_ms`,
   `popup shown … outcome`, `paste finished … outcome paste_ms`
   (`%LOCALAPPDATA%\com.askanywhere.app\logs\askanywhere.log`; no user text is logged).

## Unresolved questions

- None blocking. Open items carried into 3/7/8: 2a Remaining risks 2–6; Win+V values and
  per-app timings to re-record in the phase 8 passes.
