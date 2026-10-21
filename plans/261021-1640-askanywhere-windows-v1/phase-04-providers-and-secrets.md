---
phase: 4
title: "Providers and secrets"
status: pending
priority: P1
effort: "5d"
dependencies: [3]
---

# Phase 4: Providers and secrets

## Overview
Anthropic + Gemini variants, OpenAI-compatible presets, multi-provider config, per-command model, test connection, model listing, plain-language errors with Retry, key↔origin binding, shared provider form.

## Requirements
- Functional: N providers; per-command provider+model override; "Test connection"; errors: invalid key, quota/rate limit, model not found, bad request, context too long, content blocked, no network, timeout, server error; network drop keeps partial + Retry; delete provider ⇒ delete its key.
- Non-functional: keys only in Credential Manager (local persistence), bound to origin; never in settings, export, logs, IPC to UI (UI gets `hasKey: bool`).

## Architecture
- `enum Provider { OpenAiCompat, Anthropic, Gemini }` (extends phase 3 enum) + `list_models()`. **Test connection = model listing call**, never a generation. [RT-13]
- Variants (no SDKs, shared SSE parser + HTTP client policy from phase 3):
  - Anthropic: `POST /v1/messages`, `x-api-key`, `anthropic-version: 2023-06-01`, `stream:true`, **`max_tokens` always sent** (default 4096); parse `content_block_delta`/`message_stop`/`error`. [RT-13]
  - Gemini: `POST /v1beta/models/{model}:streamGenerateContent?alt=sse`, `x-goog-api-key`; parse `candidates[].content.parts[].text`; `promptFeedback.blockReason` (no candidates) and `finishReason` SAFETY/RECITATION/PROHIBITED_CONTENT/BLOCKLIST → `ContentBlocked`. [RT-13]
  - OpenAI-compatible presets: OpenAI, OpenRouter, Ollama (`http://localhost:11434/v1`), LM Studio (`http://localhost:1234/v1`), Custom. Model-capability rule: for reasoning models send `max_completion_tokens`, omit `temperature`; on 400 "unsupported parameter" retry once without optional params. [RT-13]
- `ProviderConfig { id, kind, display_name, base_url, default_model, params }`; params per **model override** allowed. `CommandModelRef { provider_id, model }`.
- **Key ↔ origin** [RT-3]: keyring entry stores key for `(provider_id, origin)`. Changing `base_url` origin ⇒ key not sent, UI asks re-entry. Auth header built only at send time; never cloned into logs/errors.
- Hot-swap: each request reads current `Arc<Settings>` snapshot (phase 3 store).
- `ProviderError` → i18n key; raw provider message kept in memory for a "details" toggle rendered as plain text; reqwest errors stripped via `without_url()`.

## Related Code Files
- Create: `crates/askanywhere-core/src/providers/{anthropic_provider.rs,gemini_provider.rs,provider_presets.rs,model_listing.rs,model_capabilities.rs}`
- Modify: `crates/askanywhere-core/src/providers/{mod.rs,provider_error.rs,openai_compatible_provider.rs}`
- Modify: `crates/askanywhere-core/src/settings/settings_schema.rs` (providers list, command model ref)
- Modify: `crates/askanywhere-core/src/builtin_commands.rs` (model override field)
- Modify: `crates/askanywhere-core/src/session.rs` (model resolution, Retry)
- Modify: `crates/askanywhere-platform/src/keyring_secrets.rs` (origin-bound entries, delete)
- Create: `crates/askanywhere-core/tests/fixtures/{anthropic_stream.txt,gemini_stream.txt,gemini_prompt_blocked.json,openai_stream.txt,error_*.json}`
- Create: `src-tauri/src/ipc/provider_commands.rs` (settings-window capability only); Modify: `src-tauri/src/ipc/session_commands.rs` (`retry`), `src-tauri/build.rs`
- Create: `ui/src/lib/provider-form.svelte` (shared by popup "no provider" state, settings AI tab, onboarding); Modify: `ui/src/popup/response-view.svelte` (error + Retry), `ui/src/lib/i18n/{vi,en}.json`

## Implementation Steps
1. Error taxonomy + per-provider mapping table (401/403 InvalidKey; 429/`insufficient_quota`/`RESOURCE_EXHAUSTED` Quota; 404 ModelNotFound; 400 context-length → ContextTooLong, other 400 → BadRequest; connect → Offline; timer → Timeout; 5xx Server).
2. Anthropic variant + fixtures.
3. Gemini variant + fixtures (incl. prompt-blocked).
4. Presets, capability rule, model listing.
5. Key↔origin binding + delete-on-provider-delete + tests (origin change ⇒ no key sent; redirect 307 to other host ⇒ error, no request).
6. Per-command model resolution; Retry after drop.
7. Shared provider form; replace phase 3 temporary form; IPC.
8. Ignored-by-default live tests with env keys (`cargo test -- --ignored`); keyring read-back from a fresh process test.

## Success Criteria
- [ ] Same command works with Claude, OpenAI (incl. a reasoning model), Gemini, Ollama, LM Studio, OpenRouter.
- [ ] Switching default provider applies to next request without restart.
- [ ] Each error class shows correct vi/en message (fixtures); Retry works after simulated drop.
- [ ] Key survives reboot (local persistence); not present in settings/logs (canary).
- [ ] Editing base URL host ⇒ key not sent until re-entered.

## Risk Assessment
- Provider API drift → isolated variants + fixtures; check current docs at implementation time.
- Corporate proxies: rely on reqwest default (static Windows system proxy from registry + `HTTP(S)_PROXY` env) — verify on a proxied machine during this phase; PAC/WPAD and authenticated proxies out of v1. <!-- Updated: Validation Session 1 - proxy scope resolved -->
- Local models slow first token → first-token timeout configurable per provider.
