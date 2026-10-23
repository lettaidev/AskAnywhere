# Phase 4 — provider integration test report

Date: 2026-10-22 · Build: working tree on `main` after `c858dfb` (phase 4 uncommitted)

## Automated

| Gate | Result |
|---|---|
| `cargo fmt --all --check` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace` | PASS — core 78, app shell 36 (incl. settings-window ACL, key handling), platform 11 |
| `pnpm -C ui check` (svelte-check, fail on warnings) | PASS — 0 errors / 0 warnings |
| `pnpm -C ui test` | PASS — 25 tests (presets/endpoint preview, thinking state, keymap retry/settings) |
| `pnpm -C ui build` | PASS — two pages (`index.html` popup, `settings.html`) |

New scripted-server tests (`providers/provider_stream_tests.rs`): OpenAI + Anthropic streaming,
Anthropic thinking → one `Thinking` event, token limit with no text → `CutOff`, OpenAI
`finish_reason: length` → part + `CutOff`, non-streaming both formats, no-key → no auth header,
redirect not followed, error class + message, keep-alive/first-token/idle timeouts, cancel on
drop, model listing, Test connection fallback (404 listing → small non-streamed request),
bad key → `invalidKey`. Protocol unit tests: URLs (pasted `/v1` tolerated), bodies, events.
Settings: legacy single provider converted (same id), resolution (command override → default
→ first), remove clears command choices, validation codes.

## Live — DeepSeek (`deepseek-flash`), key from env, never stored

`crates/askanywhere-core/tests/live_provider_test.rs`, 4 tests per format, all PASS (run twice: before and after review fixes).

| Scenario | OpenAI format (`https://api.deepseek.com`) | Anthropic format (`https://api.deepseek.com/anthropic`) |
|---|---|---|
| Fix grammar (vi), streaming | PASS — thinking 0.4 s, text 1.8 s | PASS — thinking 0.27 s, text 1.7 s |
| Regenerate | PASS | PASS |
| Follow-up uses history | PASS (`PINEAPPLE-42`) | PASS |
| Translate | PASS | PASS |
| Cancel mid-answer, next request OK | PASS | PASS |
| Bad key | `invalidKey` (401) | `invalidKey` (401) |
| Bad model | `modelNotFound` (400) | `modelNotFound` (400) |
| Offline / first-token timeout / recovery | `connect` / `timeout` / PASS | `connect` / `timeout` / PASS |
| Non-streaming | PASS | PASS |
| Test connection | model list `[deepseek-flash, deepseek-v4-pro]` | no list (404) → small request OK |

Local servers (Ollama, LM Studio): not installed on this machine — covered only by loopback
scripted-server tests (http + no key + no proxy). Real run pending (user).

## GUI manual round (user) — PASS 2026-10-23 (user: all checks)

`pnpm tauri dev` (inside VS 2022 vcvars64).

| # | Check | Result |
|---|---|---|
| 1 | First run: hotkey → popup says no provider → Enter opens Settings, popup closes; later: Settings link / Ctrl+, | PASS |
| 2 | Add OpenAI preset (empty model) + key → Test connection lists models to pick; DeepSeek preset → lists 2 models → Save → default | PASS |
| 3 | Add DeepSeek (Anthropic format) → Test connection "doesn't list models; test request worked" → Save | PASS |
| 4 | Notepad: Fix grammar streams with "Thinking…" first, then Replace | PASS |
| 5 | Make the other provider default → next request uses it, no restart | PASS |
| 6 | Edit base URL host → list shows "no key" → request fails with key error until key re-entered | PASS |
| 7 | Wrong key → popup error "rejected the API key" + Provider settings button → fix → Retry (Ctrl+R) works | PASS |
| 8 | Delete provider → its key gone from Windows Credential Manager | PASS |
| 9 | Ollama (if installed): preset, no key, Test connection, request | PASS |
| 10 | Upgrade path: settings.json from phase 3 (single `provider`) → appears as provider, key still works | PASS |
| 11 | Popup cannot open provider commands (ACL test) — and Settings window shows no session text | PASS |

## Phase 4 success criteria

| Criterion | Status |
|---|---|
| Same command works with Claude, OpenAI (reasoning model), DeepSeek both formats, Gemini, Ollama, LM Studio, OpenRouter | DeepSeek both formats PASS (live); others need keys / local servers — pending |
| Switching default provider applies to next request without restart | by design (settings read per request); GUI check pending |
| Each error class shows correct vi/en message; Retry after drop | classes PASS (unit + live); GUI PASS |
| Key survives reboot; not in settings/logs | Credential Manager local persistence (phase 3); no key in settings/logs (scan) |
| Editing base URL host ⇒ key not sent until re-entered | PASS (origin-bound name; old key deleted); GUI PASS |
| Both formats streaming + non-streaming; cut-off shows `CutOff` | PASS (scripted + live) |
| Keyless (Ollama) and keyed providers use the same form/config | PASS (same schema/form); real Ollama pending |

Code review: `from-code-reviewer-to-main-phase-04-providers-review-report.md` — 1 High, 5 Medium
fixed; open lows: L3 (in-stream errors show HTTP 200), L6 (no warning before origin change drops
key), L9.

## Unresolved questions
- Hotkey pressed while the settings window is in front: capture targets our own window — ignore, or open the popup without a target?
- Keys for OpenAI / Anthropic / OpenRouter / Gemini to run the cross-provider criterion, or accept DeepSeek-both-formats + scripted tests for those?
