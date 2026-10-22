# Phase 4 providers & secrets: code review

Scope: `git diff HEAD` + untracked (core providers/settings, src-tauri shell, ui settings/popup). ~1.6k LOC changed. Read-only review; cargo/pnpm not re-run (main session reports all green).

## Verdict

Core protocol work is solid: URLs, auth, max_tokens, thinking, CutOff, key↔origin binding, ACL all hold. One High functional bug (Test connection can't discover models) plus a few Medium gaps. No Critical trust-boundary defects found.

## Acceptance criteria check

| | Result |
|---|---|
| (a) formats | PASS. OpenAI `join(base,"chat/completions")`; Anthropic `unversioned()` strips pasted `/v1` then `/v1/messages`, `?limit=1000` on models. Bearer vs `x-api-key`+`anthropic-version`. max_tokens Anthropic only (OpenAI body ignores `_max_tokens`). Thinking never text (only `content`/`text_delta`/`text` blocks). CutOff on `length`/`max_tokens` incl. no-text (stream + reply). Mid-stream `error` events → `Http{200}`. |
| (b) keys | PASS w/ gaps. ProviderView has `has_key` only; `KeyInput`/`ProviderInput` no Debug; logs carry `kind`/code only. Key name = id+origin; old-origin key deleted after save; delete removes key; test `Keep` resolves saved id + *form* origin. Gaps: no automated test of admin key hygiene (M3), orphans (L1, L2). |
| (c) ACL | PASS. popup.json drops save/reset, adds `open_settings`; settings.json = 6 provider/reset cmds; tests cover settings/popup/other for both lists. Mock app never calls `AppServices::init` so `settings_reset` in ACL test can't touch real settings (verified lib.rs:147). |
| (d) Phase 3 | PASS w/ caveat. Stale-run drop (`store.append` false → return), cancel-on-drop, detail never logged, first-token fixed deadline (pings/comments don't extend) unchanged. Caveat M2: envelope events now end first-token phase for Anthropic. |
| (e) style/size | OK. Comments match house style. provider-form.svelte 348 lines (incl. CSS), tests 481 — acceptable. tsconfig BOM (L4). |
| (f) window creation | PASS. `open_settings` is `async` → `settings_window::open` runs on a tokio worker; popup close marshalled via `run_on_main_thread`; only caller is that command. |

## High

**H1. Test connection fails when model is empty → model discovery broken for 5/9 presets.**
`src-tauri/src/provider_admin.rs:174-195` (`test_provider` → `config_of` → `ProviderConfig::normalized`, provider_config.rs:111) rejects empty model with `modelMissing`. Presets OpenAI, Anthropic, OpenRouter, Gemini, LM Studio ship `model: ""` with the documented intent "Test connection lists them" (provider-presets.ts:12), and provider-form.svelte:102 explicitly handles `model.trim() === ""`. Result: user picks preset, clicks Test → generic "Something went wrong" (see M1), no model list.
Fix: validate everything except model for test; e.g. `ProviderConfig::normalized_for_test()` or in `test_provider` substitute a placeholder model only for listing and skip the ping fallback when model empty (return `missing model` hint instead):
```rust
// test_provider
let model_given = !input.model.trim().is_empty();
let config = config_of(ProviderInput { model: if model_given { input.model } else { "-".into() }, ..input }, saved)?;
// and in provider_test: if !model_given, call provider.list_models() only (no ping)
```
Add a test (scripted server) for "empty model lists models".

## Medium

**M1. Test-connection validation errors render as "Something went wrong".**
`provider_commands.rs:51-52` wraps `config_of` codes (`modelMissing`, `insecureUrl`, `credentialsInUrl`, `nameMissing`, `timeoutOutOfRange`, `maxTokensOutOfRange`, `keyNotSaved`) in `ErrorView`; form (provider-form.svelte:110-111) sees `isErrorView` → `errorText` → looks up `error.<code>` (error-text.ts:6), only `error.invalidUrl` exists → fallback `error.internal`. Save path uses `provider.error.*` correctly, test path doesn't.
Fix: in `provider_test` return validation refusals as plain string codes (like upsert) — e.g. `Result<TestView, TestError>` untagged enum `Refused(&str) | Failed(ErrorView)` — or in the form try `provider.error.<code>` first when `messageKey` misses.

**M2. First-token timeout bypassed by envelope events (new for Anthropic format).**
`anthropic_messages_protocol.rs:79-81,99` sets `progress: true` for every event except `ping`, incl. `message_start` / `content_block_stop` that servers send immediately. `stream_driver.rs:201,237-241` then switches from the first-token deadline to `now + idle` (fixed 60 s, provider_config.rs:26). So the per-provider `first_token_timeout_secs` (5-600, raised to 120 for local presets) is effectively ignored for Anthropic-format servers: a slow local model that emits `message_start` then loads >60 s without pings → Timeout despite user setting 600. Same pre-existing behaviour for OpenAI role-only first chunk (`openai_chat_protocol.rs:66`), now more visible because timeout is user-configurable.
Fix: `progress` only on real work — Anthropic: `content_block_start/delta` (text/thinking), `message_delta`; OpenAI: chunk with non-empty `content`/`reasoning*` or a finish_reason. Add scripted test "message_start then silence > idle but < first_token".

**M3. Key-hygiene logic in `provider_admin` has no automated test.**
Origin-change deletion (provider_admin.rs:131-133), delete-removes-key (151-153), `Keep` uses same id+origin only (174-192), Replace/Clear — all untested; plan success criterion "Editing base URL host ⇒ key not sent until re-entered" relies on manual check. `credential_store` is called directly so it can't be faked.
Fix: inject the store like `SettingsStore` injects `ReplaceFile` (fn-pointer trio `load/save/delete` or a small trait), then unit-test: origin change w/ Keep → old name deleted, new name absent; same origin w/ path change → key kept; test `Keep` with unknown id → no key; delete → key deleted.

**M4. Provider admin I/O runs on the main thread.**
`provider_commands.rs:19-42,69-72`: `providers_list`, `provider_upsert`, `provider_delete`, `provider_set_default`, `settings_reset` are sync `#[tauri::command]` → main thread (the project relies on that rule, session_commands.rs:4-5). They do CredRead ×N, CredWrite/Delete and a durable settings write (fsync + rename). Main thread owns hotkey/popup; a slow disk/AV scan stalls the popup and trips `main_thread_watchdog`. Settings window needs no main-thread affinity.
Fix: `#[tauri::command(async)]` (or `async fn`) for all five.

**M5. Enter pastes a CutOff/partial answer as Replace.**
`ui/src/lib/popup-keymap.ts:61`: in `failed` state with no input, Enter → `applyDefault` (Replace for rewrite commands). After CutOff the truncated rewrite replaces the user's full selection with one keystroke. Plan criterion: "cut off by the token limit shows CutOff, never pastes as complete". Error text is shown, but habitual Enter defeats it. Pre-existing for `stream` failures, but CutOff makes it routine (reasoning models + 4096 cap).
Fix: Enter in `failed` → `regenerate` (label already says Retry) or no-op; keep explicit Replace button/Ctrl+Enter for deliberate partial paste. Add keymap test.

## Low

- **L1. Orphan key on failed settings write.** provider_admin.rs:211-229: key saved before `settings.update`; on `notSaved` for a new provider (fresh id each attempt) or changed origin, the new credential is never referenced again. Fix: on update error, `forget_key(&name)` when `old` is None or `old` name ≠ `name`.
- **L2. `settings_reset` leaves keys of the discarded providers in Credential Manager forever** (provider_admin.rs:299-307). Fix (later): sweep `AskAnywhere/api-key/*` not referenced by current settings (CredEnumerate filter) after reset/delete.
- **L3. In-stream errors show "HTTP 200".** `ProviderError::http(200, …)` (openai_chat_protocol.rs:90, anthropic_messages_protocol.rs:85,108) → `error.server/quota/invalidKey/badRequest/http` messages print `(HTTP 200)`. Fix: `status: None` for in-stream errors or status-less message variants.
- **L4. `ui/tsconfig.json` gained a UTF-8 BOM** (only changed file with one). Remove.
- **L5. `error.cutOff` text tells user to raise "Max output tokens"**, but that field is hidden/unsent for OpenAI format (provider-form.svelte:207). Reword per format or generic.
- **L6. Origin change silently drops the saved key.** Form only clears the placeholder (provider-form.svelte:53,188). Add hint "Saved key is for <old origin>; it will be removed — enter a key for the new address".
- **L7. Double `open_settings`.** popup-app.svelte:32 handles Enter without `preventDefault`/`repeat` check; focused setup button also gets native click → two invokes; second `build()` fails "label exists" (warn only). Add `event.preventDefault()` and `!event.repeat`.
- **L8. Test ping fallback can't fail on a 200 non-API body** (mod.rs:178-181 discards body): captive portal / SPA fallback 200 → "Connected". Cheap fix: run `parse_reply` and accept `Ok` or `CutOff`. Also OpenAI ping has no token cap (body drops max_tokens) — acceptable per plan, note cost.
- **L9. `ProviderError::MissingKey` never constructed** (provider_error.rs:15) but listed in SETUP_ERRORS/i18n. Remove or produce it (e.g. 401 with no key saved for non-loopback).
- **L10. settings-app.svelte:24-27 `load()` rejection unhandled** → blank page, no message. Catch → `refused`.
- **L11. Plan drift**: contract lists `provider_models` IPC (phase-04 md, Contracts) — not implemented (models come from `provider_test`). Update plan text.
- **L12. Untracked strays**: `deepseek_info` (0 bytes), `image_debug/` (screenshots + desktop.ini), `.claude/.env.example` (empty placeholders, OK) — keep out of the Phase 4 commit.

## Edge cases checked (no issue)

- `unversioned`: `/v1/` → `/`; `/anthropic/v1` → `/anthropic`. `join` no double slashes.
- Same-origin format switch (DeepSeek openai ↔ /anthropic) keeps key — by design, same origin.
- Popup capability can't reach settings commands even if popup navigates to settings.html (ACL by label).
- Regenerate/follow-up keep session command (runs.rs) → same provider; prompt clears it; tested.
- `thinkingStarted` ignores stale run/session; test present.
- Empty answer cannot be applied (apply.rs:68).
- Legacy `provider` upgrade: same id + `api_key_name` format unchanged → saved key found; `skip_serializing` drops legacy field on next write.
- i18n en/vi key parity: identical.

## Recommended actions (order)

1. H1 + M1 (Test connection with empty model; proper error codes).
2. M5 (Enter on failed ≠ Replace).
3. M2 (progress semantics) with scripted test.
4. M4 (async admin commands) — one-word change each.
5. M3 (injectable credential store + tests).
6. Lows as convenient; L4, L7, L10 trivial.

## Plan follow-ups

Slices A-D appear implemented; E (live both formats) reported green by main. Success criteria still need manual round: provider matrix, reboot key persistence/log canary, origin-change re-entry (M3 would automate), Retry after drop.

## Unresolved questions

1. Is the only settings entry point the popup setup/error button until Phase 5 tray? Once a provider works, user cannot open settings to add a second provider or change default (no tray, `open_settings` reachable only via setup state / SETUP_ERRORS).
2. Should hotkey capture exclude the settings window (own process) when it is foreground?
3. Is non-streaming whole-reply budget `first_token + 60 s` intended for long reasoning answers (max 660 s)?

Status: DONE_WITH_CONCERNS
Summary: Protocols, key↔origin binding, ACL and off-main-thread window creation verified correct; one High bug (Test connection rejects empty model, breaking model discovery for 5 presets) and five Medium issues (test error codes, first-token bypass via envelope events, untested key hygiene, admin I/O on main thread, Enter pastes CutOff partial).
Concerns/Blockers: H1 should be fixed before marking phase complete.

## Disposition (main, 2026-10-22)

| # | Disposition |
|---|---|
| H1 | Fixed — empty model ⇒ Test connection lists models only (`ConnectionTest::listing_only`); test `connection_test_uses_the_saved_key_only_for_the_same_provider_and_origin` |
| M1 | Fixed — form maps status-less refusals to `provider.error.<code>` |
| M2 | Fixed — progress = text / reasoning / end only (`Chunk::progress`); test `announcements_do_not_end_the_first_token_wait` |
| M3 | Fixed — injectable `KeyStore` (Credential Manager in app, map in tests); `provider_admin_tests.rs` (origin change, clear, delete, reset, test key) |
| M4 | Fixed — admin commands `#[tauri::command(async)]` |
| M5 | Fixed — Enter in Failed retries (never pastes); keymap test |
| L1 | Fixed — settings written before the key |
| L2 | Fixed — reset removes dropped providers' keys |
| L3 | Open (cosmetic: in-stream errors show HTTP 200) |
| L4 | Fixed — BOM removed |
| L5 | Fixed — cut-off text mentions retry / shorter answer / Anthropic max tokens |
| L6 | Open (UX: no warning before origin change drops key; list shows "no key" after save) |
| L7 | Fixed — Enter guarded (repeat + in-flight) |
| L8 | Partly fixed — ping reply must parse in the API format; OpenAI ping has no token cap (reasoning models reject `max_tokens`) |
| L9 | Open (harmless) |
| L10 | Fixed — load errors shown |
| L11 | Fixed — plan contract updated |
| L12 | Strays stay out of commits |
| Q1 | Fixed — popup "Settings" link + Ctrl+, (tray in phase 7) |
| Q2 | Open — hotkey while settings window is foreground (see unresolved) |
| Q3 | Intended: non-streaming budget = first-token + 60 s |

