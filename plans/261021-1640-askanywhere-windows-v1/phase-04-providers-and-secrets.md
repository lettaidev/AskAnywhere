---
phase: 4
title: "Providers and secrets"
status: in-progress
priority: P1
effort: "5d"
dependencies: [3]
---

# Phase 4: Providers and secrets

## Overview
Anthropic-compatible adapter, presets for both formats, multi-provider config, per-command model, test connection, model listing, plain-language errors with Retry, key↔origin binding, shared provider form.

## Requirements
- Functional: N providers; per-command provider+model override; "Test connection"; errors: invalid key, quota/rate limit, model not found, bad request, context too long, content blocked, no network, timeout, server error; network drop keeps partial + Retry; delete provider ⇒ delete its key.
- Non-functional: keys only in Credential Manager (local persistence), bound to origin; never in settings, export, logs, IPC to UI (UI gets `hasKey: bool`).

## Architecture
- `enum Provider { OpenAiCompat, Anthropic }` (extends phase 3 enum) + `list_models()`. Native Gemini dropped from v1 (user, 2026-10-22): Gemini via its OpenAI-compatible endpoint. **Test connection = model listing call**, never a generation. [RT-13]
- Variants (no SDKs, shared SSE parser + HTTP client policy from phase 3):
  - Anthropic: `POST /v1/messages`, `x-api-key`, `anthropic-version: 2023-06-01`, `stream:true`, **`max_tokens` always sent** (default 4096); parse `content_block_delta`/`message_stop`/`error`. [RT-13]
  - OpenAI-compatible presets: OpenAI, OpenRouter, DeepSeek (`https://api.deepseek.com`), Gemini (`https://generativelanguage.googleapis.com/v1beta/openai`), Ollama (`http://localhost:11434/v1`), LM Studio (`http://localhost:1234/v1`), Custom. Anthropic-compatible presets: Anthropic (`https://api.anthropic.com`), DeepSeek (`https://api.deepseek.com/anthropic`), Custom. Model-capability rule: for reasoning models send `max_completion_tokens`, omit `temperature`; on 400 "unsupported parameter" retry once without optional params. [RT-13]
- `ProviderConfig { id, kind, display_name, base_url, default_model, params }`; params per **model override** allowed. `CommandModelRef { provider_id, model }`.
- **Key ↔ origin** [RT-3]: keyring entry stores key for `(provider_id, origin)`. Changing `base_url` origin ⇒ key not sent, UI asks re-entry. Auth header built only at send time; never cloned into logs/errors.
- Hot-swap: each request reads current `Arc<Settings>` snapshot (phase 3 store).
- `ProviderError` → i18n key; raw provider message kept in memory for a "details" toggle rendered as plain text; reqwest errors stripped via `without_url()`.

## Requirements review (2026-10-22)

User requirements: fully customizable providers — API format (OpenAI-compatible | Anthropic-
compatible), name, optional key, model, base URL; one config shape for cloud and local
(OpenAI, Anthropic, DeepSeek, OpenRouter, Ollama, LM Studio); both formats streaming and
non-streaming, auth, errors, cancel, timeouts; Anthropic `max_tokens` + content blocks. Checked
against this plan and live DeepSeek probes
(`reports/phase-03-live-api-integration-test-report.md`).

Already covered: N providers, display name, key optional (`Option<SecretString>`), model and
base URL editable, loopback `http://` + no proxy for local servers, key↔origin binding,
cancel by drop, first-token/idle timeouts, Anthropic `max_tokens` always sent.

Gaps added to this phase:
- **Format ≠ preset.** `ProviderConfig { id, display_name, api_format: OpenAiChat |
  AnthropicMessages, base_url, model, streaming, timeouts, params }` (+ `hasKey` for the UI);
  presets only pre-fill fields. Anthropic-compatible *Custom* (DeepSeek, others) was missing.
- **Endpoint resolution per format.** OpenAI base includes the version (`…/v1` →
  `/chat/completions`); Anthropic base excludes it (`https://api.anthropic.com`,
  `https://api.deepseek.com/anthropic` → `/v1/messages`). Changing only the URL does not
  switch protocols; the form previews the final endpoint.
- **Anthropic stream.** Emit only `text_delta`; `thinking_delta` / `signature_delta` / `ping`
  count as liveness (timers), never text; read `message_delta.stop_reason`; handle a mid-stream
  `error` event; send `x-api-key` + `anthropic-version: 2023-06-01` (DeepSeek ignores the
  version and also accepts Bearer).
- **Thinking eats `max_tokens`.** `deepseek-flash` reasons by default: with a small
  `max_tokens` the reply is a thinking block only, `stop_reason: max_tokens`, no text. Default
  4096 stays; empty answer + max_tokens → `CutOff` error with hint, never an empty Replace.
- **Silent truncation (both formats).** Phase 3 treats any `finish_reason` (incl. `length`) as
  complete. Low risk in phase 3 (no `max_tokens` sent); fixed with the error taxonomy here.
- **Non-streaming** support (requirement): `stream:false` parsing for both formats; used by the
  per-provider toggle and the Test connection fallback.
- **Test connection.** DeepSeek Anthropic `/v1/models` → 404, so "model listing only" fails for
  some Anthropic-compatible servers. Proposed: list models; on 404/405 fall back to one small
  non-streaming generation — needs user OK (this plan says never a generation).
- **Error mapping by body, not status only**: unknown model = 400 on DeepSeek; missing key =
  plain-text 401. Provider messages may contain a masked key tail and request id → stay out of
  logs (already so); the canary must not count the masked tail as a leak.
- **Optional key UX**: "clear key" for providers that need none (the phase 3 form can only keep
  or replace a saved key).
- **Reasoning latency**: ~1–1.5 s (short tasks) up to ~18 s (long answers) of reasoning before first text on `deepseek-flash`; show a "thinking…" status instead of a bare
  streaming status; per-model `params` (e.g. disable thinking) via the existing override.

## Related Code Files
- Create: `crates/askanywhere-core/src/providers/{anthropic_provider.rs,anthropic_stream_event.rs,provider_presets.rs,model_listing.rs,model_capabilities.rs}`
- Modify: `crates/askanywhere-core/src/providers/{mod.rs,provider_error.rs,openai_compatible_provider.rs}`
- Modify: `crates/askanywhere-core/src/settings/settings_schema.rs` (providers list, command model ref)
- Modify: `crates/askanywhere-core/src/builtin_commands.rs` (model override field)
- Modify: `crates/askanywhere-core/src/session.rs` (model resolution, Retry)
- Modify: `crates/askanywhere-platform/src/keyring_secrets.rs` (origin-bound entries, delete)
- Create: `crates/askanywhere-core/tests/fixtures/{anthropic_stream.txt,anthropic_thinking_stream.txt,openai_stream.txt,error_*.json}`
- Create: `src-tauri/src/ipc/provider_commands.rs` (settings-window capability only); Modify: `src-tauri/src/ipc/session_commands.rs` (`retry`), `src-tauri/build.rs`
- Create: `ui/src/lib/provider-form.svelte` (shared by popup "no provider" state, settings AI tab, onboarding); Modify: `ui/src/popup/response-view.svelte` (error + Retry), `ui/src/lib/i18n/{vi,en}.json`

## Implementation Steps
1. Error taxonomy + per-provider mapping table (401/403 InvalidKey; 429/`insufficient_quota` Quota; model not found by **status 404 or error body** (DeepSeek answers 400); 400 context-length → ContextTooLong, other 400 → BadRequest; connect → Offline; timer → Timeout; 5xx Server; non-JSON bodies (DeepSeek missing key: plain-text 401)); answer cut off (`finish_reason: length` / `stop_reason: max_tokens`) → `CutOff` keeping the partial (today it ends as a normal answer).
2. `ProviderConfig` with `api_format` + optional key + per-format endpoint resolution (see Requirements review); form shows the resolved endpoint.
3. Anthropic variant + fixtures (incl. thinking blocks, mid-stream `error` event, max_tokens with no text).
4. Non-streaming path for both formats (`stream:false` response parsing) + per-provider `streaming` toggle (default on).
5. Presets, capability rule, model listing; Test connection fallback when listing is unsupported.
6. Key↔origin binding + delete-on-provider-delete + "clear key" (no-auth providers) + tests (origin change ⇒ no key sent; redirect 307 to other host ⇒ error, no request).
7. Per-command model resolution; Retry after drop.
8. Shared provider form; replace phase 3 temporary form; IPC.
9. Live tests: extend `crates/askanywhere-core/tests/live_provider_test.rs` with `ASKANYWHERE_LIVE_FORMAT` (openai|anthropic); keyring read-back from a fresh process test.

## Build slices (decided 2026-10-22)

Decisions (user, 2026-10-22):
- Provider form lives in a **minimal Settings window** (label `settings`, own capability,
  created on open / destroyed on close; only the AI tab now, phase 5 adds the rest). Popup
  keeps `provider_status` + `open_settings`; `provider_save`/`settings_reset` leave the popup.
- Test connection: model listing first; on 404/405 one small non-streaming request (any 2xx
  = OK). Replaces "never a generation".
- "Thinking…" status: provider stream reports reasoning activity once; popup shows it until
  the first text.
- Native Gemini dropped (Gemini via OpenAI-compatible preset).

Deviations (simplifications): no per-model `params` and no model-capability rule — the
OpenAI-format body sends no `temperature`/`max_tokens` at all, so reasoning models need no
special case; Anthropic auth = `x-api-key` only. Per-command model override = schema +
resolution here, UI in phase 5 (Commands tab). Regenerate/follow-up/retry reuse the
provider resolved for the session's command.

Contracts:
- `ApiFormat { OpenAiChat, AnthropicMessages }`; `ProviderConfig { id, name, api_format,
  base_url, model, streaming=true, first_token_timeout_secs=30, max_tokens=4096 }`.
  OpenAI base includes version (`…/v1` + `/chat/completions`, `/models`); Anthropic base
  excludes it (+ `/v1/messages`, `/v1/models`).
- `Settings { providers: Vec<ProviderConfig>, default_provider, command_models:
  {command_id → {provider_id, model?}}, … }`; legacy `provider` read once and converted
  (same id ⇒ saved key still found).
- `Provider::stream → StreamEvent { Text, Thinking }`; `Provider::list_models`,
  `Provider::test_connection`. Errors: `Http { status, class, detail }` with class
  `invalidKey | quota | modelNotFound | contextTooLong | badRequest | server | other`
  (status + body), new `CutOff` (token limit; partial kept) and `ContentBlocked`.
- IPC (settings window only, async): `providers_list`, `provider_upsert`, `provider_delete`,
  `provider_set_default`, `provider_test` (lists models; empty model ⇒ listing only),
  `settings_reset`. Popup: `provider_status`, `open_settings` (setup prompt, Settings link,
  Ctrl+,).
  Key change = keep | replace | clear; origin change or delete removes the old key.

Slices (each ends with fmt, clippy `-D warnings`, all tests green):
- A. Core protocols: shared stream driver (timeouts, SSE, cancel) used by OpenAI + Anthropic
  adapters; StreamEvent; error classes, CutOff/ContentBlocked; non-streaming; model listing +
  test connection. Scripted-server tests per format.
- B. Settings: provider list, default, command overrides, legacy conversion, validation,
  resolution + tests.
- C. App shell: provider registry, provider IPC + key hygiene, settings window + capability
  + ACL tests, `session:thinking` event, popup `open_settings`.
- D. UI: settings page (second Vite entry), shared `provider-form.svelte` with presets,
  provider list (default/delete/test/models), popup setup button, Thinking…, error classes +
  Retry, i18n vi/en.
- E. Live tests both formats (DeepSeek OpenAI + Anthropic), review, docs; manual round (user).

## Success Criteria
- [ ] Same command works with Claude, OpenAI (incl. a reasoning model), DeepSeek in both formats, Gemini (OpenAI-compatible), Ollama, LM Studio, OpenRouter.
- [ ] Switching default provider applies to next request without restart.
- [ ] Each error class shows correct vi/en message (fixtures); Retry works after simulated drop.
- [ ] Key survives reboot (local persistence); not present in settings/logs (canary).
- [ ] Editing base URL host ⇒ key not sent until re-entered.
- [ ] Each format works streaming and non-streaming; an answer cut off by the token limit shows `CutOff`, never pastes as complete.
- [ ] Provider without key (Ollama) and with key use the same form and config.

## Risk Assessment
- Provider API drift → isolated variants + fixtures; check current docs at implementation time.
- Corporate proxies: rely on reqwest default (static Windows system proxy from registry + `HTTP(S)_PROXY` env) — verify on a proxied machine during this phase; PAC/WPAD and authenticated proxies out of v1. <!-- Updated: Validation Session 1 - proxy scope resolved -->
- Local models slow first token → first-token timeout configurable per provider.
