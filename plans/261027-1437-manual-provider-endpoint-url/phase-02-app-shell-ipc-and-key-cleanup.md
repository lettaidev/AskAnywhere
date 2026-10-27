# Phase 2: App shell (IPC, key cleanup on start)

## Files

- `src-tauri/src/provider_admin.rs`: `ProviderInput/View.base_url` → `endpoint_url`; remove
  `LISTING_ONLY_MODEL`, `ConnectionTest.listing_only` (return `Provider`); docs say endpoint.
- `src-tauri/src/provider_setup.rs`: `check_endpoint_url`, `spec.endpoint_url`; docs.
- `src-tauri/src/ipc/provider_commands.rs`: `provider_test` → `Result<(), ErrorView>`, calls
  `test_connection()`; drop `TestView`.
- `src-tauri/src/app_state.rs` (or the start path after `init`): when the loaded settings
  carry `dropped_key_names` and are writable → delete each key via `credential_store::delete`
  (warn on failure, code only), then `update(|s| s.clear_dropped())` to rewrite the file;
  log count only.
- `src-tauri/src/provider_admin_tests.rs`: field rename; listing-only tests replaced.

## Validation

`cargo test -p askanywhere` (src-tauri), clippy workspace.

## Risks

- Key delete must run only for the local settings file, never for imports.
- Read-only store (newer/unreadable) → skip cleanup.
