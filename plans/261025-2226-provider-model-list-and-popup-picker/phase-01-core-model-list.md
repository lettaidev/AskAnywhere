# Phase 1 — Core: model list, resolution, upgrade

## Files
- `crates/askanywhere-core/src/settings/provider_config.rs`
- `crates/askanywhere-core/src/settings/settings_schema.rs`
- `crates/askanywhere-core/src/command_catalog.rs` (`save_command`, `import_commands`)
- `crates/askanywhere-core/src/settings/settings_import_export.rs` (tests)
- `crates/askanywhere-core/src/settings/mod.rs` (re-exports if needed)

## Steps
1. `ProviderConfig.models: Vec<String>` (`#[serde(default)]`), doc: the provider's models,
   `model` (its default) always among them. `new()` sets `models = vec![model]`.
2. `normalized()`: trim each, drop empty, dedupe (first wins), put `model` in if missing
   (front), each ≤ 200 chars ("modelMissing"), at most `MAX_MODELS` = 50
   ("tooManyModels"). `has_model(&str)`.
3. `Settings::upgrade()`: for every provider, fill `models` like `normalized` (old files
   have none), then append any model a `command_models` entry names for that provider
   (old free-text choices stay valid and visible).
4. `Settings::resolve_choice(command, pick: Option<&ModelPick>) -> Result<Option<(&ProviderConfig, &str)>, &'static str>`
   — pick present: provider exists and `has_model`, else `Err("modelUnavailable")`; absent:
   today's `resolve`. `ModelPick { provider_id, model }` (serde camelCase, Deserialize).
5. `upsert_provider`: command choices on that provider whose model left the list → `model:
   None` (provider default).
6. `save_command`: a given model must be in the provider's list → `Err("unknownModel")`.
7. `import_commands`: keep the model only if the mapped provider has it (import ran
   `upgrade()` on the parsed file, so references are already in its lists).

## Tests
normalize (trim/dedupe/default inserted/too many/too long); legacy JSON without `models`
→ `[model]` after upgrade; free-text command model appended to the list; `resolve_choice`
(pick wins over command choice, unknown pick refused, none = old rules); upsert dropping a
model resets the command to default; `save_command` unknownModel; export/import round trip
keeps lists and command models.

## Risks
Downgrade: older builds ignore `models` and keep `model` → still work. A later re-upgrade
rebuilds the list from `model` + command models (extra models lost only if an old build
saved the file).
