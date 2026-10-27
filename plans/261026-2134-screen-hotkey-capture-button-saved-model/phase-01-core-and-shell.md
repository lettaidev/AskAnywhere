# Phase 1 — Core + shell

## Files
| Action | Path |
|---|---|
| modify | `src-tauri/src/hotkey_manager.rs` (`screen_hotkey()` → Ctrl+Alt+S, doc) |
| modify | `src-tauri/src/hotkey_text.rs` tests (default formats as `Ctrl+Alt+S`) |
| modify | `crates/askanywhere-core/src/settings/provider_config.rs` (`ModelPick` + `Serialize`) |
| modify | `crates/askanywhere-core/src/settings/settings_schema.rs` (`popup_model`, `saved_pick()`, cleanup in `upsert_provider`/`remove_provider`, doc of `screen_hotkey`) |
| modify | `crates/askanywhere-core/src/settings/settings_import_export.rs` (test: not imported) |
| modify | `src-tauri/src/provider_setup.rs` (`ProviderStatus.saved_pick`) |
| modify | `src-tauri/src/ipc/session_commands.rs` (`model_pick_save`, `capture_screen_area`) |
| modify | `src-tauri/src/screen_capture_flow.rs` (`Trigger::Popup(Option<TargetWindow>)`, settle) |
| modify | `src-tauri/src/session_store.rs` (getter: target of session `id`) |
| modify | `src-tauri/src/lib.rs` (register commands), `src-tauri/build.rs`, `src-tauri/capabilities/popup.json`, `src-tauri/src/ipc_acl_tests.rs` |

## Steps
1. **Hotkey.** `screen_hotkey()` = `Modifiers::CONTROL | Modifiers::ALT`, `Code::KeyS`; doc: user's
   choice, AltGr+S trade-off. Settings field doc → `"Ctrl+Alt+S"`. Existing precedence
   (main > command > screen) and upgrade path unchanged.
2. **Saved pick (core).** `ModelPick` derives `Serialize` (camelCase, same shape as IPC).
   `Settings.popup_model: Option<ModelPick>` (default None, doc: last model picked in the
   popup; not imported). `saved_pick(&self) -> Option<&ModelPick>`: only if provider exists
   and `has_model`. `upsert_provider` / `remove_provider` drop it when it no longer resolves.
   `merge` untouched (current value kept).
3. **ProviderStatus.** `saved_pick: Option<ModelPick>` = `settings.saved_pick().cloned()`.
4. **`model_pick_save(model: Option<ModelPick>)`.** Some → must resolve (`modelUnavailable`);
   store via the settings store (read-only / write error → error code, logged without
   content). No `settings:changed`. Logs provider id + model only (not user content).
5. **`capture_screen_area(session_id)`** (sync, main thread): id must be current; take the
   session's `target` (clone); `close_session(id, Close)` — only proceed when the state table
   closed it (refused while capture/paste starts); then `HotkeyManager::on_press()`:
   `Open(token)` → `screen_capture_flow::start(app, token, Trigger::Popup(target))`; other →
   log and stop. Not gated by pause (explicit click, like the tray).
6. **Flow.** `Trigger::Popup(target)`: target = the old one (no foreground read; `is_terminal`
   already set), its rule re-checked (blocked → refusal as today); settle wait before the grab
   applies to Tray and Popup (popup hide must be off-screen in the frozen frame).
7. **ACL.** Both commands in `APP_COMMANDS`, `popup.json`; ACL tests: popup allowed, other
   windows denied.

## Tests
- core: old file without `popup_model` → None; roundtrip; `saved_pick` None for a gone
  provider/model; cleared by `remove_provider` and by `upsert_provider` dropping the model;
  `merge` keeps current `popup_model`.
- shell: `format(&screen_hotkey()) == "Ctrl+Alt+S"`; hotkey manager tests still pass; ACL tests.
- `cargo fmt --check`, clippy `-D warnings`, `cargo test --workspace`, `cargo deny`.

## Result (2026-10-26)
Done. Gates green (fmt, clippy -D warnings, cargo test: core 148, shell 77). Review
(`reports/code-review-261026-core-and-shell-report.md`): no Critical/High. Fixed: M1 file keys
snake_case (`stored_pick` serde module; IPC stays camelCase); L1 busy → `Err("busy")` before
closing; L2 stale id → `sessionClosed`; L3 one `listing()` helper + `settings_admin::change_quietly`;
L4 merge keeps the local pick (test); L5 doc comments; L7 `unlocked_target` test.
Kept: L6 — Insert after a popup-started capture relies on the original popup's
password-field check; hotkey-started screen areas have no such check at all, so no
regression. Button during Streaming closes + cancels like ×; the UI disables it then.
Phase 2 notes: skip `model_pick_save` when `readOnly`; docs mention Ctrl+Alt+S also takes
JetBrains' Settings shortcut, and users who saved the old default explicitly are moved too.

## Risks
- Ctrl+Alt+S owned by another app → screen hotkey "in use"/inactive; Settings shows it.
- Frozen frame shows a fading popup → settle wait (250 ms as tray); verify manually.
- Rollback: revert commit; `popup_model` ignored by older builds.
