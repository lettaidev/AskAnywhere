## Code Review Summary: manual provider endpoint URL

### Scope
- Files: 31 changed in the working tree + 3 new (`legacy_provider_drop.rs`, `provider-url.ts`, `provider-url.test.ts`), 2 deleted (provider-presets)
- LOC: about +476 / -545
- Focus: uncommitted diff vs HEAD, plan `plans/261027-1437-manual-provider-endpoint-url/`
- Re-ran: `cargo test -p askanywhere-core --lib settings` (38 pass), `pnpm -C ui test` (49 pass). fmt, clippy and the full workspace were not re-run; I relied on your report.

### Overall
The core, IPC and UI code is correct and small. The key-to-origin binding, the read-only guards and import isolation all hold. Two gaps: the docs half of phase 3 was never done (AC6 fails), and the legacy drop is not gated on schema version.

### Acceptance criteria
1. Requests go to the exact endpoint URL: MET. `mod.rs` posts to `self.endpoint.clone()`. Test `requests_go_to_the_endpoint_url_as_typed` covers query and trailing `/`.
2. Form: MET. No preset select, no endpoint preview, no datalist. `apiFormat` starts null. Radios are `required`. Test and Save both refuse with `form.formatMissing`.
3. Test connection: MET. One non-streamed ping, `parse_reply` check, the `en`/`vi` 404 text says endpoint URL. Without a model it now returns `modelMissing` (the old list-only mode is gone, consistent with the decision).
4. Old `base_url` file: MET (store test + admin test). Providers, refs, default, popup pick and keys are gone, and the file is rewritten. The `.bak` keeps the v1 file, which is fine because it holds no keys.
5. Old export: MET. `skipped` counts dropped providers, and the current dropped list stays empty (test).
6. No Gemini, no provider names in UI hints or README: **NOT MET**. UI is clean, README is not (H1).
7. Gates: you report them passing; I re-ran only part of them (above).

### High
- **H1. Phase-3 docs not done, so AC6 fails.**
  - `README.md:19-21` and `:54-56` (EN + VI) still list OpenAI/Anthropic/Gemini/DeepSeek/OpenRouter/Ollama/LM Studio and say "The guide links to a free Gemini key".
  - `docs/system-architecture.md:52` still says the onboarding window has a Gemini link and an `open_link` grant. This is a security-posture doc that is now wrong.
  - `docs/system-architecture.md:180` still says `{base}/chat/completions` and `{base}/v1/messages`. `:265` and `:282` still say "base URL". `:335-338` still describe presets, the endpoint preview and the server model list as suggestions.
  - `docs/privacy-statement.md:12` still says "Test connection / model list".
  - The `docs/development-roadmap.md` entry is missing.
  - Phase-3 also asked for the README live test env text. README has no `LIVE_BASE` text, so that part is OK.

### Medium
- **M1. The legacy drop runs on files of any schema version.** Where: `crates/askanywhere-core/src/settings/legacy_provider_drop.rs:14-26`, `:45-47`.
  - Any provider entry with `base_url` and no `endpoint_url` is dropped, even in a v2 file. Example: a hand-edited or partly corrupted v2 file.
  - At startup `forget_dropped_providers` then deletes the key for that id+origin and rewrites the file. Without this rule the file would fail to parse and be held read-only (Unreadable), with nothing deleted.
  - This is exactly the "must not swallow genuinely corrupt entries" case you asked about.
  - Fix: partition only when `schema_version` is missing or < 2, e.g. `let legacy = value.get("schema_version").and_then(Value::as_u64).is_none_or(|v| v < 2);`. Apply the same rule to the legacy `provider` field.
  - Effect on import: a v2 export holding a `base_url` entry would then be rejected as `notSettings` instead of counted as skipped. Both outcomes are acceptable.
- **M2. A key placed in the query string is not protected.** Where: `http_client_policy.rs:29-36`, `ProviderConfig.endpoint_url`.
  - Query strings are allowed (your decision). A user who pastes `?key=…` or `?api-key=…` stores the secret in plaintext in `settings.json`, in `.bak`, and in export files (docs say exports never carry keys). It also shows in the Settings list (`providers-section.svelte:100`).
  - Not logged: provider errors carry no URL and there is no URL in tracing (checked).
  - Suggestion that keeps the decision: add to `form.endpointUrlHint` "Put the API key in the API key field, not in the URL". Optional: refuse well-known key query parameters. This is a product call (see questions).
- **M3. The read-only guard of the startup key deletion has no test.** Where: `src-tauri/src/provider_admin.rs:232`.
  - The code is correct as read, but nothing proves it.
  - Add a test: write a v3 file with a `base_url` provider and save its key, call `forget_dropped_providers`, then assert the key is still there and the file bytes are unchanged.

### Low
- **L1. "Used exactly as typed" is not literal.** `provider_config.rs:208` stores the `Url` serialization:
  - a host-only URL gains a trailing `/`;
  - a default `:443` is removed;
  - `./` and `../` segments are resolved;
  - non-ASCII characters are percent-encoded or converted to punycode.

  The request URL is identical, so no functional problem. The comments at `provider_config.rs:174-175` and the plan's "host case only" overstate this; fix the wording only.
- **L2. Stale comment** at `provider_config.rs:33`: "Kept as its own field so builds before model lists still read the file". Since v2, old builds cannot read providers at all: a missing `base_url` turns the whole file into defaults, read-only. Reword or drop.
- **L3. Possible orphan keys.** `reset_settings` (`provider_admin.rs:204-211`) deletes keys only for listed `providers`, not for `dropped_providers`. This only matters for a newer-schema file that still has `base_url` entries, which is practically unreachable, and the uninstall prefix sweep cleans up. Note only.
- **L4. Scope drift.** The `plans/261021-1640-askanywhere-windows-v1/plan.md` diff only removes the final newline. Revert it.
- **L5. Silent loss on upgrade.** Upgraders with `onboarding_done=true` lose all providers with no notice; the popup just shows the "not set up" status. This is within your decision; question below.
- **L6. Anthropic test ping can fail.** Test connection now always sends a chat with `max_tokens` 16. Anthropic-format servers that force thinking may answer 400 (`max_tokens` below the thinking budget); `/v1/models` used to avoid this. Informational.
- **L7. Visibility nit.** `legacy_provider_drop::settings_from_value` is `pub` inside a private mod; `pub(super)` is tighter.

### Touchpoint checks (b)
All of these are OK:
- **Key binding:** `key_name` and requests use the same `check_endpoint_url` result, and redirects are `Policy::none`. An edit that changes only the path keeps the key, by design.
- **Upsert, delete, reset key handling:** unchanged.
- **Command model refs, default, popup pick:** cleared by `forget_provider` before `upgrade()`/`fill_model_lists`. Custom command choices live in `command_models`, so they are covered too.
- **Import:**
  - the imported `dropped_providers` are never merged into the current settings;
  - no keys are deleted on import (`settings_admin.rs:203-211`).
- **Store:**
  - newer file: read-only, and the startup deletion is skipped;
  - unreadable or corrupt JSON: defaults, nothing dropped, nothing deleted;
  - `(Err, newer)`: defaults, read-only.
- **Order of the startup deletion:** keys are deleted first, then the file is rewritten. A crash in between is idempotent (the next start drops them again), and `CredDeleteW` treats NotFound as Ok.
- **Earliest single `provider`:** the key naming `AskAnywhere/api-key/{id}/{origin}` is the same since the first provider commit (5dd68e4), so its key is found and deleted.
- **All production parse paths** go through `settings_from_value`: store load and import parse (grep checked).

### Contract changes (c)
Beyond the plan's list:
- New public core API: `DroppedProvider`, `Settings::dropped_providers` and `clear_dropped_providers`. Additive.
- `ImportSummary.skipped` now also counts legacy providers.
- `normalized()` no longer trims a trailing `/`.
- Exports are now `schema_version` 2, so older builds refuse to import them (`newerVersion`). This follows from the bump.
- The `open_link` Rust signature lost its webview argument; the invoke args are unchanged.
- `KEY_PAGE_HOST` was removed.
- `Settings: PartialEq` now includes the dropped list.

None of these is harmful.

### Pattern and stale-reference check (d, e)
- Comment style matches the code around it.
- i18n: none of the removed keys is still referenced; all new keys are used; `en`/`vi` have the same keys.
- No `baseUrl`, `TestView`, `list_models`, `ConnectionCheck` or `LIVE_BASE` remains in code.
- The only stale text is in docs and README (H1) plus L2.
- `openai_chat_protocol.rs:1-2` still names Gemini; this describes protocol compatibility and is acceptable.

### Logging and secrets
- The new logs carry only `count`, a key error kind and a settings error. No URL, user text or key is logged.
- ACL: onboarding is now denied `open_link` (test updated); the popup keeps it.

### Startup work on the main thread
Acceptable:
- it runs once;
- it runs before hotkey and popup init;
- each credential deletion takes milliseconds, plus one fsynced write and the `.bak` copy;
- the settings init right before it already does file I/O on this thread.

The "off the main thread" rule in `provider_commands.rs` is about IPC commands while the popup is live.

### Recommended actions
1. Write the phase-3 docs: README EN+VI, system-architecture, privacy-statement, roadmap (H1).
2. Gate the legacy drop on `schema_version` < 2 or missing (M1).
3. Add the read-only no-op test for `forget_dropped_providers` (M3).
4. Add the hint text that keys belong in the key field (M2), pending your decision.
5. Fix the comment wording (L1, L2) and revert the `plan.md` newline change (L4).

### Plan status
Phases 1 and 2 are complete. Phase 3: the UI and i18n part is complete, the docs part is not done. The plan table still says "pending" for all three phases; the lead should update it.

### Unresolved questions
1. Should the endpoint hint warn against putting the key in the query string, or should known key params be refused (M2)?
2. Do you want a one-time notice for upgraders whose providers were dropped (L5)?
3. Was the README/docs update deliberately left for a later step?
