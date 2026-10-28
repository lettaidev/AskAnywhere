# Full codebase review — AskAnywhere (2026-10-27, HEAD d1ca702)

Scope: core, platform, src-tauri, ui, tools, CI (~28.5k LOC). 4 parallel code-reviewers + main-session spot checks.
Area reports: `code-reviewer-261027-1548-{core-crate,platform-crate,src-tauri-shell,ui-tools-ci}-review-report.md`.

## Verification gates (run fresh, main session)
| Gate | Result |
|---|---|
| `cargo fmt --all --check` | pass |
| `cargo clippy --workspace --all-targets --locked -D warnings` | pass |
| `cargo test --workspace --locked` | pass — 269 passed, 0 failed, 13 ignored (live/interactive/real clipboard) |
| `pnpm -C ui check` (svelte-check --fail-on-warnings) | pass |
| `pnpm -C ui test` | pass — 49 tests / 10 files |
| `cargo deny`, `pnpm audit`, `tauri build` | not run |

Verdict: no Critical. 4 High, 13 Medium, ~15 Low. Redaction, sanitizer/XSS, FFI/unsafe, ACL grants, IPC types, i18n: clean.
✔ = verified by main session reading code. C = CONFIRMED (traced), P = PLAUSIBLE (runtime-dependent).

## High
1. ✔C **Release `verify` checks fail open** — `.github/workflows/release.yml:59-68` (+ `:97-99`). Multi-line pwsh `run:` only exits with last `$LASTEXITCODE`; failing fmt/clippy/ui check hidden if last cmd passes. No CI gate on tagged commit either. Fix: one cmd per step (as `ci.yml`), or `if ($LASTEXITCODE) { exit $LASTEXITCODE }`.
2. ✔C **Import silently unblocks user-blocked apps** — `settings_import_export.rs:98-102`, `app_rule_schema.rs:106-111`. `relaxes()` compared to built-in preset, not local rule; `extend` replaces whole local override. Local `{blocked:true}` on `mybank.exe` (no preset) + imported `{newline_key:enter}` → unblocked, text captured+sent. Fix: check vs effective local rule / merge field-wise; test.
3. ✔P **Popup rebuild after WebView2 crash builds webview on main thread** — `popup_recovery.rs:97` called from `on_window_event` (`lib.rs:136`). Repo's own rule `tool_window.rs:17-19`: "deadlocks on Windows". Recovery path likely hangs whole app. Fix: build off main thread (as `tool_window::open` callers do); test by killing msedgewebview2.
4. P **Late copy permanently overwrites user clipboard** — `clipboard_capture.rs:29,64-66`. 400 ms wait → `Empty`, stop watching; copy arriving later (RDP/Citrix/VM, busy Excel/Electron) never restored. Fix: short background watcher restoring snapshot on late seq change.

## Medium
5. ✔C **Answer text events readable by every window** — `ipc/session_events.rs:88` `emit_to(popup)`; Tauri delivers to any-target listeners; settings/history/onboarding all have `core:event:allow-listen`. Violates code-standards IPC rule. Defense-in-depth (CSP strict). Fix: `tauri::ipc::Channel` per run.
6. ✔C **Finished answer reported as Timeout** — `stream_driver.rs:249`. Server sends `finish_reason:stop`, keeps stream open → 60 s wait then error. Fix: `Err(_) if answer.finished => answer.stopped = true`.
7. P **Credentials in endpoint query stored/exported plaintext** — d1ca702 dropped query-string refusal (`http_client_policy.rs:29-43`). `?key=`/`?token=` → `settings.json`, `.bak`, exports. (Flagged by core + tauri reviewers.) Fix: refuse/warn on key-like params, allow `api-version`.
8. P **Unbounded stream** — no `max_tokens` (OpenAI), idle timer reset per chunk, no total cap; `SseParser` `data` grows across lines (`sse_stream_parser.rs:51-57`). Looping local model → memory grows until Stop. Fix: total size cap → CutOff.
9. C **History file doesn't self-heal** — torn-line repair only on first append per run (`history_store.rs:168-175`); `read_to_string` fails on any invalid UTF-8 (`:290-295`) → history bricked until clear.
10. C/P **Explorer target = almost any app** — `target_window_info.rs:108-111` descendant match (3 levels). Other app's clipboard write taken as selection; early readers mark paste payload read.
11. P **Clipboard restore budget 200 ms** — `clipboard_snapshot.rs:144`, `clipboard_access.rs:18-19`. Target still holding clipboard (Office HTML parse) → restore fails, answer stays forever. Fix: 1–2 s restore budget.
12. ✔C/P **CF_DIB + CF_DIBV5 both snapshotted** — `clipboard_access.rs:117-123`. 4K screenshot ×2 + PNG ≈ 70 MB > 64 MiB cap → capture `ClipboardUnsafe`, paste `ClipboardBusy`. Fix: keep first DIB variant.
13. P **Restore after 3 s timeout → hung target pastes old clipboard** (maybe a password), reported `Pasted` — `clipboard_paste.rs:113-124`. Mitigate: skip restore while `IsHungAppWindow`, "unconfirmed" outcome.
14. C/P **`model_pick_save` durable write on main thread** — `ipc/session_commands.rs:186-199` (fsync + MoveFileEx retries up to 450 ms + writer mutex). Touches no window → `#[tauri::command(async)]`.
15. C/P **Blocking dialogs/I/O on tokio workers** — `settings_commands.rs:576,596` `blocking_*` dialogs; `history_commands.rs:130-178` decrypt/rewrite without `spawn_blocking`. Stalls streams on 1–2 vCPU.
16. P **Signing key step shares runner with untrusted build code** — `release.yml:96-128` (cargo install, build.rs, UI build precede key-holding step; pwsh loads profiles). Fix: split build job / sign job, `pwsh -NoProfile`.
17. ✔C **History "Clear all" failure hidden** — `history-app.svelte:35-43`: `load()` success resets `error`.

## Low
- Platform: snapshot→write gap overwrites concurrent clipboard change (L1); owner window 2 s start timeout caches `None` forever (`clipboard_owner_window.rs:59-62`); 2 error paths free pixels unzeroed (`screen_grab.rs:55,107`); partial `SendInput` may leave modifiers held; UIA char cap per range not total.
- Core: empty `data:` SSE event → BadResponse; non-streaming server → misleading Stream error; link allowlist uses `contains` (`markdown_to_sanitized_html.rs:120`: `https://bank.com` passes if input has `https://bank.com.vn/...`); bad later SSE line drops earlier events in chunk; no provider count cap on import.
- Shell: paste hide timeout loses answer silently (`paste_flow.rs:151-166`); late capture leaves LL keyboard hook armed (`capture_flow.rs:175-188`); `history_copy` doesn't claim work token; new work can start during Quit wait (tray/popup capture bypass pause); `SessionResult` lacks prompt; reset of unreadable settings leaves API keys in Credential Manager.
- UI: `open_link` failures silent + stale `pendingLink`; history search out-of-order results; any `settings:changed` remounts popup; `reset()` doesn't bump `refreshes`; `isLocalUrl` matches `127.example.com` (label only).
- Repo: `context.html` (CDN mockup), `.claude/.env.example` untracked — don't commit.

## Suggested fix order
1. Quick wins (≤1 h): #1, #6, #17, #12, empty-SSE filter.
2. Safety: #2 (+test), #3 (+manual crash test), #7.
3. Clipboard robustness batch: #4, #11, #10, #13, L1.
4. Threading: #14, #15; then #5 (Channel migration), #8, #9.
5. Release hardening: #16, CI gate on tag.

## Unresolved questions
- Explorer (rename box, address bar) a supported target? Sets severity of #10.
- Answer size cap acceptable? Limit for long translations?
- Removing legacy providers deletes their keys (d1ca702) — intended without letting user copy them?
- Ctrl+Alt+S default collides with JetBrains Settings + Polish AltGr+S (README notes it) — accepted?
- Popup-saved model overrides command's own model for command hotkeys (`capture_flow.rs:210`) — intended (README implies yes)?
- Tagged release allowed from commit that never passed `ci.yml`?
