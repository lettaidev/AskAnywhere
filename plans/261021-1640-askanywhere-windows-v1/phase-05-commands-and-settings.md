---
phase: 5
title: "Commands and settings"
status: in-progress
priority: P2
effort: "5d"
dependencies: [4]
---

# Phase 5: Commands and settings

## Overview
On-demand Settings window (General, AI, Commands, Advanced tabs; Per-app & Privacy tabs added in phase 6) on top of the phase 3 settings store. Custom command CRUD, global AI rules, hotkey change, import/export. **Beta-0 cut line at end of this phase.** [RT-5]

## Requirements
- Functional:
  - Commands: add/edit/delete/reorder/enable/disable; fields name, emoji, instruction, default action (replace/insert/copy/view), model override, translate target language; restore defaults (built-ins only, or reset all).
  - Global AI rules editor + reset.
  - General: hotkey (via `hotkey_manager`, pause-aware; RegisterHotKey failure → "already used by another app" + note app-local shortcuts can't be detected), interface language, launch at startup, theme (system/light/dark), close-on-click-outside (applies only in Ready state, per phase 3 table).
  - Advanced: text length limit, import/export settings JSON.
- Non-functional: settings window created on open, destroyed on close; own capability file.

## Architecture
- Uses phase 3 store (single writer, durable writes). No migrations framework; `schema_version` + serde defaults. [RT-5]
- **Import** [RT-3]: validate schema; every imported provider gets a **new id** and `hasKey=false`; commands merged by `builtin_id` or appended. Export = settings JSON (keys structurally absent).
- Command order explicit `order` field; numbering shown in UI = global order (Alt+N).
- Launch at startup: `tauri-plugin-autostart`.
- Settings window: Svelte multi-tab; AI tab uses shared `provider-form.svelte`.

## Related Code Files
- Create: `crates/askanywhere-core/src/command_catalog.rs`, `crates/askanywhere-core/src/settings/settings_import_export.rs`
- Modify: `crates/askanywhere-core/src/{builtin_commands.rs,settings/settings_schema.rs}`
- Create: `src-tauri/src/settings_window.rs`, `src-tauri/src/ipc/settings_commands.rs`, `src-tauri/capabilities/settings.json`
- Modify: `src-tauri/src/hotkey_manager.rs` (replace main hotkey), `src-tauri/build.rs`
- Create: `ui/src/settings/{main.ts,settings-app.svelte,general-tab.svelte,ai-tab.svelte,commands-tab.svelte,command-editor.svelte,advanced-tab.svelte,hotkey-recorder.svelte}`, `ui/src/lib/settings-client.ts`
- Modify: `ui/src/lib/i18n/{vi,en}.json`

## Implementation Steps
1. Command catalog logic + tests (reorder, disable, restore defaults keeps custom).
2. Settings window lifecycle (create/destroy) + capability.
3. General tab: hotkey recorder (rejects bare keys / Win-only combos; manual entry for AltGr layouts) → `hotkey_manager` replace; respects pause.
4. Commands tab with keyboard reorder (Alt+↑/↓) + drag; command editor.
5. AI tab (shared provider form, default provider/model, global rules).
6. Advanced: text limit, import/export + tests (imported providers new ids, no keys).
7. Autostart, theme override, language switch.
8. **Beta-0 checklist**: hotkey, popup, 3 provider families, commands, settings, blocklist, terminal Copy-only, FFI guards, unsigned private-beta installer + manual update instructions; 3–5 testers.

## Decisions (2026-10-22, user)
- Built-ins fully editable (name, emoji, instruction, action, model, answer language); stored as
  overrides by built-in id (unset field = shipped default, so later text fixes still arrive).
  Built-ins can be disabled, not deleted. Restore: built-ins only (custom kept) or reset all.
- "Answer language" on every command: empty = auto (text's language; Translate = vi↔en), else
  appends "Write the result in {language}."
- Autostart now (`tauri-plugin-autostart`, off by default; OS entry is the source of truth).
- Beta-0: build the unsigned NSIS installer + checklist; tester distribution stays with the user.
- Hotkey while settings window is in front: already handled — own-process windows are no target,
  popup opens in Ask-anything mode (no capture, no paste).

## Build slices
- **A core** — `command_catalog.rs`: `CommandEntry {id, enabled, name?, emoji?, instruction?,
  default_action?, answer_language?}` in `Settings.commands` (vec order = Alt+N order; built-ins
  missing from the list are appended, unknown non-custom ids dropped); resolve, save (validated,
  default-equal fields stored as unset), delete (custom only), reorder (permutation of ids),
  enable, restore (built-ins | all; clears their model choices). `DefaultAction` gets serde.
  Settings: `commands`, `ai_rules?`, `hotkey?`, `language` (system/vi/en), `theme`
  (system/light/dark), `max_input_chars` (20 000; 1 000–100 000). Prompt: editable rules + fixed
  "text is data" line + answer language. `limit_input(text, max)`.
- **B import/export** — `settings_import_export.rs`: parse (≤1 MB, newer schema refused),
  merge (providers new ids, no keys; built-ins merged by id; custom commands new ids; command
  model choices remapped; prefs taken; hotkey applied only if it registers), export JSON.
- **C shell** — `hotkey_manager`: stored main hotkey, swap = register new → unregister old
  (rollback on failure, paused ⇒ store only), `registered` flag; canonical hotkey text
  ("Ctrl+Alt+K"), Ctrl or Alt required. `ipc/settings_commands.rs`: `settings_general`,
  `setting_set`, `hotkey_set`, `commands_list`, `command_save`, `command_delete`,
  `command_set_enabled`, `commands_reorder`, `commands_restore`, `settings_export`,
  `settings_import` (Rust file dialogs via `tauri-plugin-dialog`); `ui_prefs` for both windows;
  popup gets `settings:changed` after every change (refetch commands + prefs). Popup commands
  and runs read the catalog; `SessionView.inputLimit`.
- **D UI** — settings tabs General / AI (providers + global rules) / Commands / Advanced;
  `hotkey-recorder.svelte` (record or type), `command-editor.svelte`, reorder with Alt+↑/↓ and
  drag; theme via `data-theme`; language switch re-renders both windows.
- **E verify + Beta-0** — tests, review, `pnpm tauri build`, checklist report.

## Success Criteria
- [ ] Custom command appears immediately in popup with its Alt+N number. (built; GUI pending)
- [ ] Hotkey change works without restart and doesn't un-pause. (unit tests PASS; GUI pending)
- [ ] Settings window closed → RAM back near baseline (measured). (pending)
- [x] Imported file never reuses an existing provider's key (test).
- [ ] Beta-0 build delivered to testers. (installer built; distribution pending)

Status 2026-10-22: slices A–E built; review 1 High + 3 Medium fixed
([test report](./reports/phase-05-commands-settings-test-report.md)). Reserved hotkeys
(Ctrl+C/V/X/A/Z/Y, Alt+1..9, …) refused; saved hotkey that fails at startup falls back to the
default (no tray yet).

## Risk Assessment
- Hotkey recorder on AltGr layouts → manual entry fallback.
- Beta feedback may reshuffle phases 6–7 → buffer in plan.
