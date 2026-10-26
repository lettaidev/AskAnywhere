# Docs report: screen-area capture (2026-10-26)

Commits: 34c1bd8 (core), 5c56b5b (platform), faa5f6f (app shell), c7f29fa (UI).
Every claim was checked against code with grep or the file's module header before writing.

## Files changed

| File | Change |
|---|---|
| `docs/system-architecture.md` | Status line; `SensitiveImage` and image prompt builder in core row; grab/overlay/WIC in platform row; screen flow and screen hotkey in shell row; new "Screen-area modules" table (12 files); tray line gets "Capture screen area" first; pause also turns off the screen hotkey; CSP `img-src 'self' data:`; canary covers a screen-area image, `-Images` scan; `SensitiveImage` in Logging; new "### Screen area" subsection (8 steps) under Main flow; `Selecting` in the state machine; `screen_hotkey` in preferences; hotkey change rule for screen hotkey; history `screen_area` entry; `imageNotSupported` in the error list |
| `docs/privacy-statement.md` | Sending row (picture, question, AI rules; no app name; first request + Regenerate/follow-ups; to the user's provider). Storage row (pictures never stored; memory only). Paragraph: picture may show other apps; only foreground app's blocklist is checked; history keeps "Screen area" marker + question + answer. Vietnamese section mirrors all three |
| `docs/code-standards.md` | Redaction: `SensitiveImage` rules; `Canvas` zeroed on drop; WIC internal buffers not zeroed |
| `README.md` | en + vi: "Screen area" paragraph (hotkey or tray, drag, Esc/right-click cancel, thumbnail, Copy/Insert, no Replace, vision model, Retry keeps area, hotkey in Settings → General); tray menu lists Capture screen area; Settings lists screen-area hotkey |
| `docs/development-roadmap.md` | Changelog line dated 2026-10-26: phases 1–4 done, phase 5 pending |

Not touched: code, `plans/` (except this report), `context.html`, `.claude/`.

## Verified facts (grep / file headers)

- Default `Ctrl+Alt+Shift+Space` (`hotkey_manager.rs` `screen_hotkey()`); `screen_hotkey` setting; tray label "Capture screen area" is first in `tray_menu.rs`.
- Esc (`VK_ESCAPE`) and right-click (`WM_RBUTTONDOWN`) cancel in `screen_region_overlay_wndproc.rs`; 8 logical px drag minimum in `screen_region_geometry.rs`; 2-minute timer.
- Blocklist: only the foreground target's `rule.blocked` is checked (`screen_capture_flow.rs`).
- `imageNotSupported` (`provider_error.rs`, `error-text.ts`), `replaceNotForScreen` (`session_store/apply.rs`), `screen_area` history field (`history_store.rs`).
- CSP `img-src 'self' data:` in both `csp` and `devCsp` (`tauri.conf.json`).
- Image prompt includes the user's rules, no app name (`image_prompt_builder.rs`).
- `SensitiveImage` uses `Zeroizing` bytes; `Canvas` `Drop` zeroes pixels (`gdi_dib_canvas.rs`).
- Canary: `log_privacy_canary_test.rs` sends an image; `privacy-canary-scan.ps1 -Images` flags image markers.
- UI labels: "Insert" / "Copy" / "Regenerate" / "Retry" (en + vi); tab "General" = "Chung".

## Unresolved questions / concerns

1. **Validator not run.** `node .claude/scripts/validate-docs.cjs docs/` could not run: the Bash tool was blocked by an auto-mode classifier error on two attempts. Line counts were checked with grep instead (all files under 800 LOC). Run the validator before merging.
2. **Manual Windows checks.** Phase 5 is pending in `plan.md`. The docs describe the code as written, not a live run on Windows with a real vision model. The roadmap line says so.
3. **WIC buffers.** `wic_image_encoder.rs` says WIC's internal bitmaps are freed without zeroing. This is in code-standards only. Decide whether privacy-statement should mention it (it is memory-only, so likely a non-issue for users, but it is a known limit).
4. **Image in every follow-up.** The docs say the picture is sent with the first request and again for Regenerate and follow-ups (the image stays in the conversation). Confirm that is the intended privacy wording.
5. **Vietnamese wording.** New vi text is written from the vi.json labels; a native review is advised.
6. **Out of scope, not edited.** `docs/project-overview-pdr.md`, `docs/app-compatibility-matrix.md` and `docs/deployment-guide.md` may need a screen-area mention later.

Status: DONE_WITH_CONCERNS
Summary: Five docs updated for screen-area capture (en + vi where bilingual), all facts grep-verified against code; report at `D:/Developer/Others/Ask Anywhere/plans/261026-1545-screen-area-capture/reports/docs-manager-261026-screen-area-docs-report.md`.
Concerns/Blockers: validate-docs.cjs not run (Bash classifier error); phase 5 manual verification still pending.
