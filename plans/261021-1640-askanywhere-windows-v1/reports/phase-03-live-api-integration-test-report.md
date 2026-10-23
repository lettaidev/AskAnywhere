# Phase 3 — live API integration test report

Date: 2026-10-22 · Provider: DeepSeek · Build: working tree on `main` (after `85a2704`)

## Endpoint / model verification (official docs, 2026-10-22)

| Item | Docs | Live probe |
|---|---|---|
| Model id | `deepseek-flash` (served by DeepSeek-V4.1-Flash); also `deepseek-v4-pro`. Legacy `deepseek-v4-flash` accepted, retired | `GET /models` lists both; unknown name → 400 listing valid names |
| OpenAI format | base `https://api.deepseek.com` | `/chat/completions` stream OK, ends `data: [DONE]` |
| Anthropic format | base `https://api.deepseek.com/anthropic`; `x-api-key`; `anthropic-version` ignored | `/v1/messages` stream OK; Bearer auth also accepted; `/v1/models` → **404** |

Sources: https://api-docs.deepseek.com/ , https://api-docs.deepseek.com/guides/anthropic_api

**Config tested:** the requested Anthropic-format config is **not runnable on the phase 3 build** —
only `Provider::OpenAiCompatible` exists (Anthropic adapter = phase 4). Same key + model tested
via DeepSeek's OpenAI-compatible endpoint (user decision 2026-10-22). Anthropic format probed
with curl only, findings feed phase 4.

Key handling: read from a scratch file outside the repo into env `ASKANYWHERE_LIVE_API_KEY`;
not in source, commits, logs or this report.

## Automated live tests — `crates/askanywhere-core/tests/live_provider_test.rs`

Real `Provider::stream` + `prompt_builder` (same code the popup uses), `#[ignore]` by default.
Run: `cargo test -p askanywhere-core --test live_provider_test -- --ignored --nocapture --test-threads=1`
with `ASKANYWHERE_LIVE_BASE_URL` / `_MODEL` / `_API_KEY`.

| Scenario | Result | Evidence |
|---|---|---|
| Command (fix-grammar, Vietnamese without diacritics) streaming | PASS | answer correct, diacritics intact (no U+FFFD); first piece 1.65 s, total 1.71 s |
| Regenerate (same request again) | PASS | new answer, 1.62 s |
| Free prompt (no selection) | PASS | 0.45 s |
| Follow-up uses history | PASS | code word given only in turn 1 returned in turn 2 |
| Translate command | PASS | vi → en, 0.95 s |
| Cancel mid-stream (drop after 5 pieces) | PASS | next request on the same shared client OK (connection close itself unit-tested on a local server) |
| Bad key | PASS | `Http{401, detail}` |
| Bad model | PASS | `Http{400, detail}` (DeepSeek: 400, not 404) |
| Offline (refused connection) | PASS | `connect` |
| First-token timeout | PASS | `timeout` |
| Recovery after each error | PASS | good request answers |

Totals: 3 tests / 11 scenarios, all pass (2 runs; final run 27.6 s, after review fixes).
Code review: `from-code-reviewer-to-main-live-provider-test-review-report.md` — key never exposed; 4 medium (shared client, 1 ms timeout, local servers that skip model check, no-op drop assert) + lows fixed. Regression gates: `cargo fmt --check`,
`cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace` — green.

Observations (no phase 3 defect):
- `deepseek-flash` reasons before answering on both formats (~1–1.5 s of `reasoning_content`
  before text on short tasks; **~18 s on a 600-word essay prompt**). Reasoning chunks keep the
  first-token/idle timers alive (already handled); the popup shows only its "streaming" status
  meanwhile — UX follow-up for phase 4 ("thinking…" status / per-model thinking off).
- Error details from DeepSeek contain a masked key tail (`****d000`) and request id. Details are
  shown in the popup only, never logged (`answer_stream::fail` logs code + status).

## GUI manual round (user) — PASS 2026-10-23 (user: all checks)

Setup: `pnpm tauri dev` → hotkey in Notepad → "no provider" form: base URL
`https://api.deepseek.com`, model `deepseek-flash`, key.

| # | Check | Result |
|---|---|---|
| 1 | Notepad: select text → Ctrl+Alt+Space → Alt+1 (Fix grammar) streams → Enter = **Replace** in place; prior clipboard restored | PASS |
| 2 | **Insert below** (Ctrl+Enter) puts answer on the line(s) below the selection | PASS |
| 3 | **Copy** (Ctrl+Shift+C) → clipboard holds plain answer; target unchanged | PASS |
| 4 | **Stop** (Esc while streaming) keeps the partial answer; Esc again closes | PASS |
| 5 | **Regenerate** (Ctrl+R) replaces answer with a new one | PASS |
| 6 | **Follow-up**: type "make it shorter" after an answer → uses previous answer | PASS |
| 7 | Close mid-stream (hotkey) then reopen → previous content never visible | PASS |
| 8 | Error recovery: wrong key in form → error shown → fix key → next request works | PASS |
| 9 | Word: Fix grammar → Replace end to end | PASS |
| 10 | Windows Terminal: only Copy offered; KeePassXC: toast only, clipboard unchanged | PASS |
| 11 | Keyboard-only; typing "5 ideas" in input never runs command 5 | PASS |
| 12 | VS Code empty selection → "ask anything" mode (review M7) | PASS |

Phase 3 success criterion "Ollama + OpenAI key" — DeepSeek (OpenAI-compatible) covers the
cloud half; Ollama (loopback, no key) still needs one run.

## Phase 3 acceptance status

| Criterion | Status |
|---|---|
| Notepad + Word Fix grammar → Replace (Ollama + cloud key) | provider path PASS (live); GUI PASS; Ollama pending |
| Stop partial / Regenerate / follow-up history / close cancels HTTP | provider path PASS (live); GUI PASS |
| Previous session never visible on next show | PASS (GUI) |
| Keyboard-only; "5 ideas" never runs a command | unit tests PASS; GUI PASS |
| Windows Terminal Copy-only; KeePassXC toast only | unit tests PASS; GUI PASS |
| Unit/property tests green | PASS |

**Phase 3 not complete** until the GUI round + Ollama run pass.

## Unresolved questions
- Ollama installed locally for the loopback/no-key run? If not, accept LM Studio or defer to phase 4.
