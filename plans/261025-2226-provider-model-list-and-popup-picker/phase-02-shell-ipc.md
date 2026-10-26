# Phase 2 — Shell: provider IPC, per-request pick

## Files
- `src-tauri/src/provider_admin.rs` (+ `provider_admin_tests.rs`)
- `src-tauri/src/provider_setup.rs`
- `src-tauri/src/answer_stream.rs`
- `src-tauri/src/ipc/session_commands.rs`
- `src-tauri/src/capture_flow.rs` (command hotkey run: no pick)

## Steps
1. `ProviderInput.models` (`serde(default)`), `ProviderView.models`; `config_of` passes
   them; `normalized` does the checks. Test connection unchanged (tests `model`).
2. `ProviderStatus` + `default_provider_id` and `choices: Vec<ModelChoice { provider_id,
   provider_name, model }>` in provider order, default model first per provider. No URL,
   no key (same exposure class as today's name/model).
3. `provider_setup::provider(services, command, pick)` → `resolve_choice`; error
   `SessionError::app("modelUnavailable")` → shown in the answer area like `noProvider`.
4. `answer_stream::start(app, id, kind, pick)`; log `model` name on "request started"
   (a model id, never user text) so the real-app check can see which model ran.
5. `run_command`/`send_prompt`/`follow_up`/`regenerate` get `model: Option<ModelPick>`.
   Missing argument = `None` (Auto). Capture-flow hotkey runs pass `None`.

## Tests
provider_admin: upsert keeps the list, view returns it, bad list refused. Existing ACL
tests unchanged (no new command). Session commands compile with the optional arg.

## Risks
Error code must exist in i18n (`error.modelUnavailable` or reuse refused.* path) — check
`ui/src/lib/error-text.ts` mapping.
