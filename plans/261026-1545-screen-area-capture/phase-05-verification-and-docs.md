# Phase 5 — Verification + docs

Runs after phases 1–4. Owns: privacy canary test, canary scan script, docs. May add observed
provider error bodies as fixtures to `provider_error_tests.rs` (phase 1 file; phases are
sequential, so no parallel edit).

## Files
| Action | File | What |
|---|---|---|
| modify | `crates/askanywhere-core/tests/log_privacy_canary_test.rs:69-75` | request carries a canary image; scan logs for its bytes and base64 |
| modify | `tools/privacy-canary-scan.ps1:31` | extra default patterns: PNG/JPEG base64 magic (`iVBORw0KGgo`, `/9j/4`) |
| modify | `docs/system-architecture.md` | crates table, Windows/tray line, Main flow "Screen area" subsection, state machine (`Selecting`), CSP line, settings (`screen_hotkey`), history (`screen_area`), `imageNotSupported` in error list |
| modify | `docs/privacy-statement.md` | "What is sent": screen region image to your provider; "What is stored": never stored (memory only, not in history/logs); note region = whatever is visible incl. other apps; en + vi |
| modify | `docs/code-standards.md` (Redaction) | screen pixels/images are `SensitiveImage` (redacted `Debug`, zeroized, never logged/written) |
| modify | `README.md:23-58` | user guide en + vi: Ctrl+Alt+Shift+Space / tray, Esc cancels, Copy/Insert, vision model needed |
| modify | `docs/development-roadmap.md` | changelog line 2026-10-xx: screen area capture |
| modify | `plans/261026-1545-screen-area-capture/plan.md` | status + Result section |

## Automated gates
`cargo fmt --all --check` · `cargo clippy --workspace --all-targets -- -D warnings` ·
`cargo test --workspace` · `cargo deny check` · `pnpm -C ui check` · `pnpm -C ui test` ·
`pnpm tauri build` (release CSP + installer < 15 MB).
Ignored-by-default: `cargo test -p askanywhere-platform -- --ignored screen_grab` (interactive desktop).
Optional live: `live_provider_test` with an image against a vision model.

## Test matrix
| Level | What |
|---|---|
| Unit (core) | image type/limits, golden text bodies, image bodies, error classes, image prompt, state table, history marker, settings field |
| Unit (platform) | geometry, crop, dim, WIC encode/scale/JPEG fallback/thumbnail |
| Unit (shell) | hotkey slot + precedence, screen session lifecycle/apply/view/history, tray labels, ACL (unchanged) |
| UI (vitest) | `hasInput`, runCommand with image, i18n parity |
| Integration | privacy canary (image bytes never in logs/errors) |
| Manual E2E | checklist below, dev build then release build |

## Manual checklist (record results in plan.md Result)
Overlay
- [ ] Ctrl+Alt+Shift+Space: all monitors freeze + dim instantly; cursor is a cross; nothing moves underneath (video playing stays frozen).
- [ ] Drag shows undimmed area + border, in all four drag directions; no flicker on a 4K monitor.
- [ ] Release → popup near the cursor with thumbnail; image matches the dragged pixels.
- [ ] Esc, right-click, a click without drag, drag < 8 px, Alt+Tab, Win+L → overlay gone, no popup, focus back in previous app, hotkeys work at once.
- [ ] Ctrl+Alt+Shift+Space again / Ctrl+Alt+Space during the overlay → overlay closes.
- [ ] Multi-monitor: secondary left of and above primary (negative coords); region across the monitor boundary.
- [ ] Mixed DPI: 100 % + 150 % (and 200 % if available): crop exact on both monitors and across.
- [ ] The overlay itself never appears in the image; settings window open behind → appears normally.
- [ ] Tray → "Capture screen area": menu not in the image; result Copy-only.
Rules
- [ ] Busy: Ctrl+Alt+Shift+Space during a text capture/paste is ignored; popup open → press closes it.
- [ ] Pause from tray → Ctrl+Alt+Shift+Space does nothing; Resume → works. Tray item works while paused.
- [ ] Password manager (KeePass/Bitwarden desktop) in front → blocked notice, no overlay.
- [ ] Settings: change screen hotkey (record + type), "already used" (take one owned by another app), equal to main / a command hotkey → refused; while paused → stored, active after resume; main/command editors refuse Ctrl+Alt+Shift+Space.
- [ ] Upgrade case: user with main = Ctrl+Alt+Shift+Space → main keeps working, screen hotkey shown inactive.
Request + actions
- [ ] Vision model (OpenAI or Gemini or Claude): Ask/Explain/Summarize/Translate/Rewrite + free prompt answer about the image; Regenerate and a follow-up ("what colour was the button?") still see it.
- [ ] Non-vision model (DeepSeek text, Ollama text model if available): "This model can't read images — pick another model"; note the real error body → add as fixture.
- [ ] Model picker → switch to a vision model → Retry works in the same popup.
- [ ] Copy → clipboard has the answer. Insert (Ctrl+Enter) → pasted at the caret in Notepad; Word gets rich text for generated answers.
- [ ] Windows Terminal / admin app / no target → Copy only; Replace never visible; Enter copies.
- [ ] Excel cell selected → multi-line answer Insert refused.
Privacy
- [ ] History on: entry shows "Screen area", prompt + answer only; `history.jsonl` line length stays small (no image).
- [ ] `tools/privacy-canary-scan.ps1 -Canary <text visible in the captured region>` → PASS (logs, app data, temp); logs show only `screen area captured` metadata.
- [ ] No new file under `%TEMP%` or app data during a capture (compare folder listings before/after).

## Docs content notes
- Architecture Main flow: add "Screen area (Ctrl+Alt+Shift+Space / tray)": token only for the grab →
  `Selecting` → overlay (own thread) → crop/encode (≤1568 px, PNG/JPEG ≤ 5 MB base64) →
  popup; Copy/Insert; image only in the first user turn; `imageNotSupported`.
- CSP line: `img-src 'self' data:` with the reason (thumbnail; answers never render images).
- Privacy statement: the region may include other apps' content; only the foreground app's
  blocklist is checked; nothing written to disk.

## Risks / rollback
| Risk | L×I | Mitigation |
|---|---|---|
| Manual checks skipped on mixed DPI (hardware) | M×M | if unavailable, use Windows "Change the size of text" per monitor on a 2-monitor setup; list as not-run in Result otherwise |
| Docs drift from code | L×L | write docs from the merged code; verify claims with grep before commit |
Rollback: docs-only and test-only edits; revert freely.
