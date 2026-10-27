# Phase 1: Core (endpoint URL, protocols, test, legacy drop)

## Files

- `crates/askanywhere-core/src/providers/http_client_policy.rs`: `check_base_url` →
  `check_endpoint_url`; allow query; keep fragment/credential/scheme/insecure checks; tests.
- `crates/askanywhere-core/src/providers/mod.rs`: `ProviderSpec.base_url` → `endpoint_url`;
  `Provider.base` → `endpoint`; `chat()` posts to `endpoint`; drop `list_models`,
  `parse_model_list`, `join`, `LIST_TIMEOUT`, `ConnectionCheck`; `test_connection()` →
  `Result<(), ProviderError>`: ping with `self.model`, `parse_reply` must succeed. Update
  `ApiFormat` docs (format ≠ URL).
- `openai_chat_protocol.rs`, `anthropic_messages_protocol.rs`: remove `chat_url`,
  `models_url`, `unversioned` (+ their tests); `stream_driver::Exchange` loses both fields.
- `provider_stream_tests.rs`: mock server endpoints become full paths; test-connection tests
  rewritten (ping only; query string reaches server; 404 → `Http{404}` error).
- `settings/provider_config.rs`: `base_url` → `endpoint_url` (docs: complete URL);
  `normalized()` uses `check_endpoint_url`, stores `url.as_str()` (no trailing-slash trim).
- `settings/settings_schema.rs`: `SCHEMA_VERSION = 2`. `providers` deserialized per entry:
  an entry with `base_url` and no `endpoint_url` is a legacy provider → not loaded; its
  API-key credential name (`api_key_name(id, origin(base_url))`, skipped if URL invalid) goes
  to `#[serde(skip)] dropped_key_names: Vec<String>`; `upgrade()` then cleans references
  (command_models, default_provider, popup pick) like `remove_provider`. Any other malformed
  entry still fails the whole file (unchanged: read-only). Accessors:
  `dropped_key_names()`, `clear_dropped()`.
- `settings/settings_import_export.rs`: `merge` adds dropped legacy count to `skipped`;
  never exposes key names to callers for deletion.
- `settings/settings_store.rs`: "newer" test uses version 3.
- `tests/live_provider_test.rs`: env `ASKANYWHERE_LIVE_ENDPOINT_URL`; test-connection test
  adapted. `tests/log_privacy_canary_test.rs`: full endpoint path.

## Steps

1. URL policy + tests. 2. Provider/protocol + stream tests. 3. ProviderConfig + tests.
4. Schema legacy drop + tests (old file loads, refs cleaned, key names computed, malformed
   non-legacy entry still unreadable). 5. Import skip count test. 6. Live/canary tests.

## Validation

`cargo test -p askanywhere-core`, clippy on core.

## Risks

- Untagged/manual per-entry parse must not swallow real corruption → only `base_url`-without-
  `endpoint_url` entries are legacy.
- Origin of key unchanged by design (scheme://host:port of endpoint).
