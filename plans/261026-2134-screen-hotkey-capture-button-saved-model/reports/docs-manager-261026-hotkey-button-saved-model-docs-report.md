# Docs report: Ctrl+Alt+S hotkey, popup capture button, remembered model (2026-10-26)

## Current state
Docs described the old default `Ctrl+Alt+Shift+Space`, the popup model pick as per-popup only, and had no mention of the popup capture button. Verified each claim against code before writing (no code edited).

## Changes
| File | Change |
|---|---|
| `README.md` | EN + VI: screen hotkey `Ctrl+Alt+S`; header button (closes popup, keeps target app, Insert still pastes, tray-opened stays Copy-only); AltGr+S (Polish layouts) and JetBrains Settings trade-offs; model pick remembered across popups and restarts, overrides command models until Auto |
| `docs/system-architecture.md` | Model resolution step: saved pick (`popup_model`), command hotkey auto-run included. Screen-area section: three start paths, `capture_screen_area(sessionId)`, default `Ctrl+Alt+S`. Model picker: `model_pick_save(model)`, 400 ms debounce, read-only case, `ProviderStatus.savedPick`. Preferences: `screen_hotkey` default and old-default migration; new `popup_model` bullet (snake_case on disk, not imported, cleared on removal, exported). Export/import: `popup_model` not taken |
| `docs/development-roadmap.md` | One dated entry, 2026-10-26 |

No IPC command list exists in `docs/`, so none was added; the new commands are named inline where they apply.

## Verified in code
- `hotkey_manager.rs` `screen_hotkey()`: Ctrl+Alt+S, with the AltGr doc comment.
- `settings_admin.rs`: saving a hotkey equal to the default stores `None`, so old-default users move and custom values stay.
- `settings_schema.rs`: `popup_model`, `saved_pick()`, `set_popup_model()`, cleanup on removal; `settings_import_export.rs` leaves `popup_model` untouched.
- `provider_config.rs`: `stored_pick` serde module (snake_case on disk); `ModelPick` is camelCase over IPC.
- `session_commands.rs`: `capture_screen_area`, `model_pick_save` (no `settings:changed`).
- `screen_capture_flow.rs`: `start_from_popup`, `Trigger::Popup`, 250 ms settle for tray and popup starts.
- `popup-app.svelte`: button hidden when locked or in setup; disabled while streaming or applying.
- `popup-session.svelte.ts`: 400 ms save delay, `captureScreenArea`, read-only path.
- `provider_setup.rs`: `ProviderStatus.saved_pick`.

## Not changed (deliberate)
- `docs/development-roadmap.md` line 37 (2026-10-26 entry, earlier that day) still says `Ctrl+Alt+Shift+Space`. It is a dated history line and was accurate when written; the new entry records the change. Edit it if you want history rewritten.
- `plans/` files, untouched as requested.
- No other stale occurrences in `docs/` or `README.md`. "this popup only" / "pick lasts" / "starts on Auto" appeared only in the old text I replaced.

## Gaps and checks
- `node .claude/scripts/validate-docs.cjs` was NOT run. The Bash tool failed on every command (including `echo hi`) with `unexpected EOF while looking for matching`, so no shell command ran. Run it manually: `node .claude/scripts/validate-docs.cjs docs/`.
- Line counts after edit: `system-architecture.md` 354, `README.md` 142, `development-roadmap.md` 43 (all under the 800 LOC limit).
- Behavior of the button while hotkeys are paused is verified by code reading only (`start_from_popup` has no pause check), not run.
- "JetBrains Settings = Ctrl+Alt+S" is an external fact (IDE default keymap), not verified in this repo.

## Unresolved questions
1. Keep the historical roadmap line (37) with the old hotkey, or rewrite it?
2. Should the validator run be redone in a working shell?

Status: DONE_WITH_CONCERNS
Summary: README, system-architecture and development-roadmap updated for the Ctrl+Alt+S default, the popup capture button and the remembered model; claims checked against code. validate-docs.cjs not run because the Bash tool was broken.
Concerns/Blockers: Validator not run (Bash unavailable). Historical roadmap line still names the old hotkey by design.
