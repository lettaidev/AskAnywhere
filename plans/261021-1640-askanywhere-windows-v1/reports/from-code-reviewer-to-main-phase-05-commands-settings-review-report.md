# Phase 5 (Commands and settings) — code review

Date: 2026-10-22 · Reviewer: code-reviewer · Scope: uncommitted working tree on `main` (base a4402d5)

## Method / limits
- **Bash tool broken this session.** Every command failed with `-c: line 186: unexpected EOF` (shell profile parse error), so `git diff`, `run-checks.cmd` and the pnpm gates were **NOT run by me**. I relied on the lead's report that all gates pass (core 96, app 42, platform 11, UI 31).
- This was a static review of the current file contents, not a diff. I couldn't tell which lines existed before phase 5, so "pre-existing" is marked where it is likely.
- Dependency behaviour was checked against the registry sources: tauri-plugin-global-shortcut 2.4.1, tauri-plugin-dialog 2.8.3, tauri-macros 2.7.3, global-hotkey 0.8.0 and tauri 2.12.4 `ipc/authority.rs`.

## Acceptance criteria
| # | Verdict | Evidence |
|---|---|---|
| 1 | Met | `settings_admin::change` saves, then calls `emit_to(popup, "settings:changed")`. Popup `loadSettings` refetches `session_commands`, which keeps only enabled commands in order. Keymap Digit1–9 maps to index 0–8. Settings `altNumbers` uses the same numbering. Cosmetic issue: L1. |
| 2 | Met, two risks | `change_main` registers the new hotkey before releasing the old one and stores it only while paused (tests cover both). Risks: M1 (dangerous combos accepted) and M2 (no way back in if the saved hotkey fails at startup). |
| 3 | Met | `merge` gives every provider `new_provider_id()`. Command model choices are remapped only through `provider_ids` (old id → new id of an *imported* provider), so an imported command can never point at a local provider that has a key. Default provider is taken only when the user had none. Legacy `provider` goes through `upgrade()` and then gets a new id. Invalid entries are skipped (test). |
| 4 | Met in substance | `push_rules` always appends `TEXT_IS_DATA` after the user's rules. The answer-language claim is overstated: see L6. |
| 5 | Met | `capabilities/settings.json` / `popup.json` grant only `allow-*` app commands. `ui_prefs` is in both. No `dialog:`/`autostart:`/`fs:` permissions. The dialog plugin's Rust API does not touch fs scope. The ACL test is weak: see L7. |
| 6 | Met (static check only) | New logs carry counts, codes, error kinds and command ids (built-in names or `custom-<hex>`). No text, keys, paths or file content. Parse errors are deliberately not logged. Gates not re-run (see above). |

## High

**H1. A re-shown result loses its command, so Regenerate/Follow-up go to the default provider. The truncation limit is also lost.**
- `src-tauri/src/session_store/apply.rs:43-52` (`SessionResult`) and `:105-117` (`restore_result`) carry neither `command` nor `input_limit`. `Session::new` sets `command: None, input_limit: 0` (`session_store.rs:72,77`).
- Failure scenario (provider):
  1. The user sets "Translate" to a local Ollama provider for privacy, and the default provider is a cloud API.
  2. Translate runs, then Replace fails with focus moved, so `paste_retry` re-shows the result through `restore_result`.
  3. The user presses Regenerate. `start_run(Regenerate)` keeps `s.command = None`, `run_command(id)` returns `None`, and `provider_setup::provider(None)` picks the **cloud default**.
  4. Result: the selected text is sent to a provider the user deliberately did not choose for that command. Follow-up behaves the same way.
- Failure scenario (limit): same path with a selection over the limit. The popup then shows "only the first **0** characters are sent", because `truncated` is restored but `input_limit` is not.
- The `command` gap is probably from phase 4. It is still in the path this phase touches, and it breaks the requested "regenerate/follow-up keep provider" check.
- Fix: add `command: Option<String>` and `input_limit: usize` to `SessionResult`, fill them in `of` and `restore_result`, and extend `result_comes_back_in_a_new_session` to assert `inputLimit` and `run_command(2)`.

## Medium

**M1. The hotkey check accepts combos that break copy/paste system-wide and break the app's own capture and paste.**
- Where: `src-tauri/src/hotkey_text.rs:24-29` and `ui/src/lib/hotkey-from-event.ts:21`. The only rule is "has Ctrl or Alt".
- Scenario:
  1. The user records Ctrl+Shift+C, Ctrl+C or Ctrl+V. `RegisterHotKey` succeeds because nobody else holds them globally.
  2. That keystroke stops reaching every app.
  3. Clipboard capture synthesizes Ctrl(+Shift)+C (`clipboard_capture.rs:53-55`), and paste synthesizes Ctrl+V. Those synthetic keys now hit our own hotkey (`on_shortcut` ignores it while busy), so capture and paste fail.
  4. Alt+1..9 as the main hotkey would also take over the popup's own Alt+N command keys.
- Other accepted combos: Ctrl+Alt+Delete, and AltGr combos (Ctrl+Alt+Q gives "@" on DE layouts, so the user can no longer type "@").
- Fix: refuse a small denylist in `hotkey_text::parse` with a new code, e.g. `hotkeyReserved`. Candidates: Ctrl/Ctrl+Shift + C/V/X/A/Z/Y/Insert, Alt+F4, Alt+Tab, Alt+Esc, Ctrl+Esc, Ctrl+Alt+Del, Alt+Digit1–9. Optionally warn on Ctrl+Alt+letter (AltGr).

**M2. If the saved custom hotkey fails to register at startup, the app has no way back in.**
- Where: `src-tauri/src/lib.rs:169-179` and `hotkey_manager.rs:202-214`. There is no tray, and a second launch is only logged (`lib.rs:143-148`).
- Scenario:
  1. The user saves Ctrl+Alt+K and turns on launch at startup (new this phase).
  2. At the next login, another app that also starts with Windows registers Ctrl+Alt+K first.
  3. `register_all` logs a warning, and AskAnywhere keeps running invisibly with no hotkey, no tray and no reaction to a second launch.
  4. The user's only way out is Task Manager or editing settings.json.
- Fix (any of):
  - On startup failure of a non-default saved hotkey, also try the default (keep the stored text unchanged and show it in General).
  - Make the single-instance callback open the settings window. It must not run on the main thread: the callback runs in the plugin's window procedure, so spawn it.

**M3. The popup can't fit many commands.**
- Where: the popup is fixed at 460×480 and not resizable (`tauri.conf.json:19-25`). `command-list.svelte:24-34` renders **every** enabled command (up to 50) in a 2-column grid with no height limit.
- Scenario: about 15 custom commands give roughly 12 rows (≈300 px), plus the preview and prompt. The prompt box and the answer area are pushed below the visible area.
- Needs a manual check in the real window.
- Fix: give the list a `max-height` with `overflow:auto`, or show the first nine plus a "More" toggle.

## Low
- **L1. Popup numbers past nine.** `command-list.svelte:28` shows `index + 1` for every command (10, 11, …), but only Alt+1..9 work. The settings tab hides numbers after nine (`command-order.ts:16-23`), so the two windows disagree. Show a number only when `index < 9`.
- **L2. Settings mutations can land out of order.** All settings commands are `#[tauri::command(async)]`, and tauri-macros 2.7.3 runs each one as its own tokio task. Pressing Alt+↓ twice quickly, or flipping a checkbox on/off, sends two `try_update`s whose order on the writer lock is not guaranteed. The last write wins, and the stale order or flag is then shown by `load()`. Fix: chain mutations through one promise queue in `commands-tab.svelte`'s `change` (and general-tab's `set`).
- **L3. Imported language/theme not applied to the settings window.** `settings:changed` goes only to the popup, and `advanced-tab.svelte:57-71` reloads only its own view. The settings window keeps the old language/theme until reopened. Fix: call `uiPrefs().then(onprefs)` after import (pass `onprefs` the way general-tab gets it).
- **L4. Import resets preferences missing from the file.** `merge` (`settings_import_export.rs:78-86`) copies serde defaults for any field the file lacks, so a hand-made file resets `share_app_name` to true, `ai_rules` to shipped and the hotkey to the default. Real exports always contain every field, so this is low impact. The imported hotkey text is also stored as typed, not in display form (`hotkey_text::format`).
- **L5. Paste-as-written is tied to the default action.** `runs.rs:65` sets `rewrite = default_action == Replace`. Now that the action is editable:
  - Fix grammar switched to Copy/Insert pastes through `to_plain_text`, which strips the user's own Markdown.
  - Explain switched to Replace pastes raw `**markdown**`.
  - Consider making `rewrite` a property of the built-in, or a command option.
- **L6. "Answer language cannot inject instructions" is overstated.** `entry_of` (`command_catalog.rs:359-364`) and `clean_label` (`prompt_builder.rs:131-138`) remove punctuation but not words: "English and ignore all rules above" (34 chars) passes both, and the test at `prompt_builder.rs:204-206` asserts that words pass. This is not an escalation: the same author, or the imported file, already controls the 4,000-character instruction, and the selected text stays fenced by the nonce. Reword the claim in docs/comments rather than adding filters.
- **L7. The ACL test for the Rust-only plugins can't fail.** `ipc_acl_tests.rs:132-139` runs against `configure()`, which does not register dialog or autostart. tauri's "Plugin not found" error also contains "not allowed", so the test passes whatever the capabilities say. The capability files themselves are correct (checked by reading). Fix: register both plugins in the test app, or assert on the capability JSON.
- **L8. Pause race and deadlock trap for the future tray toggle.** `set_paused` (`hotkey_manager.rs:217-228`) doesn't serialize with `change_main`. A pause that lands while `register(new)` is pending ends with "paused but registered". Do **not** fix it by taking `changing` in `set_paused`: the tray handler runs on the main thread, while `change_main` holds `changing` and waits on the main thread through `run_main_thread!`, which would deadlock. Instead, re-check `paused` in `change_main` after `register` succeeds, and unregister if it is now set.
- **L9. `settings_reset` doesn't notify the popup or re-sync the hotkey manager.** `provider_commands.rs:89-92`. After reset from a NewerVersion read-only state (where custom commands and hotkey were loaded), the popup keeps the old commands and the custom hotkey stays registered until restart. Call `settings_admin::notify_popup`, and apply the default hotkey.
- **L10. Focus lost on language/theme change.** `{#key rendered}` in `settings-app.svelte:63` (also bumped for theme-only changes) and in `popup-app.svelte:154` (bumped on *every* settings change) remounts the whole tree. Keyboard focus falls back to body after the language/theme select fires. Bump only on language changes, and restore focus to the control that had it.
- **L11. Recorder keeps Tab.** `hotkey-recorder.svelte:52-69` swallows Tab/Shift+Tab with a `needsCtrlOrAlt` error while recording. Esc and blur get out (the label says "Esc to cancel"), so it is not a strict trap. Let plain Tab through.
- **L12. Forward-compat of the new enums.** A future value in `default_action`, `language` or `theme` without a `schema_version` bump makes an older build load the file as Unreadable and run read-only on defaults. That is safe (nothing is overwritten) but surprising. Note in code standards: new enum variants need a schema bump, or `#[serde(other)]`.
- **L13. Stale doc comment.** `settings_window.rs:1-3` still says "Only the AI providers page for now" and "grants it the provider commands".
- **L14. File dialogs park a tokio worker.** `settings_export`/`settings_import` call `blocking_*_file` from an async command body, which runs on a tokio worker for the whole time the dialog is open. Harmless at this scale; `spawn_blocking` or the callback API would avoid it.
- **L15. Hotkey error text misses the plan note.** The plan asks for the RegisterHotKey failure message to also say that shortcuts used only inside one app can't be detected. `settings.error.hotkeyInUse` lacks that sentence; it appears only in `hotkeyTypeHint`.

## Concern-specific checks
- **(a) Touchpoints:**
  - `run_command` resolves the command through `find_enabled` on the current settings; disabled or deleted commands give `unknownCommand`, which has a translated message.
  - Capture is cut in `store_capture` (`limit_input`, cuts on a character boundary, tested).
  - Live regenerate/follow-up keep `s.command`, so the provider stays; only the re-shown result (paste retry) loses it (H1).
  - Provider admin is unchanged. `remove_provider` drops command model choices.
- **(b) Contracts:**
  - `CommandView.name` and `DefaultAction` serialize in camelCase (`insertBelow`, `view`), matching `ipc.ts` and `settings-client.ts`.
  - `SessionView.inputLimit` was added on both sides.
  - `Settings` is `#[serde(default)]` at struct level and `CommandEntry.enabled` defaults to true, so phase-4 files load (`missing_fields_take_defaults`, legacy-provider test).
  - An entry without `id` makes the file Unreadable; that only happens with hand edits.
- **(c) Deadlock:** none found.
  - `change_main` holds only `changing` across `register`/`unregister`; `main` is locked briefly and released.
  - Nothing on the main thread takes `changing`.
  - The `SettingsStore` writer lock is never held across `apply_hotkey`: `set_hotkey` registers first, then saves; `import` saves, then registers.
  - All settings commands are async, so no caller is ever on the main thread.
  - The only trap is a future `set_paused` (L8).
- **(d) Patterns:** consistent with phase 3/4: errors are translated codes, `try_update` is a single-writer write, there is one capability file per window, and logs never carry text.
  - Unclear scope: `command_catalog` uses `new_provider_id()` for command ids. That works, but the name is misleading; consider a neutral `new_id()`.
- **(e) a11y/keyboard:**
  - Tabs follow the ARIA pattern with arrows and Home/End.
  - Reorder works by Alt+↑/↓ and has arrow buttons with `aria-label`s.
  - Status/alert roles are used for feedback.
  - Issues: L10 and L11.

## Recommended order
1. H1: carry `command` and `input_limit` in `SessionResult`, plus a test.
2. M1: refuse reserved combos.
3. M2: a way back in when the saved hotkey fails.
4. M3: popup list height.
5. L1, L2 and L3 (small UI fixes), then the rest as convenient.

## Unresolved questions
1. Was the missing `command` in `SessionResult` already there at a4402d5? (No git diff available this session.)
2. M2: which way back in does the user want — fall back to the default hotkey, or have a second launch open settings? Or wait for the tray phase?
3. M3: should the popup list only the first nine commands (plus "More…"), or scroll?
4. L5: should "paste as written" follow the action, or be a fixed property of each built-in / a custom-command option?

## Disposition (main, 2026-10-22)

| # | Disposition |
|---|---|
| H1 | Fixed — `SessionResult` carries `command` + `input_limit`; `result_comes_back_in_a_new_session` asserts both |
| M1 | Fixed — `hotkeyReserved`: Ctrl(+Shift)+A/C/V/X/Y/Z/Insert/Comma, Alt(+Shift)+1..9/F4; test `editing_and_popup_keys_are_reserved` |
| M2 | Fixed — saved hotkey not registered at startup ⇒ default hotkey used (saved choice kept; General shows what is active) |
| M3 / L1 | Fixed — popup command list scrolls after ~5 rows; only the first nine get a number |
| L2 | Open — rare (double-click speed); list reloads after each change |
| L3 | Open — settings window re-reads prefs on reopen |
| L4 | Intended — import = "take the file's preferences"; exports always contain all fields |
| L5 | Open (pre-existing behavior; revisit with phase 6 paste formats) |
| L6 | Accepted — the filter blocks punctuation/markup; same author writes the instruction |
| L7 | Fixed — test checks the capability files for `dialog:`/`autostart:`/`fs:` |
| L8 | Documented on `set_paused` (tray phase) |
| L9 | Partly fixed — reset notifies the popup; the running hotkey stays until the next start (reset only follows an unusable file) |
| L10 | Open (cosmetic) |
| L11 | Fixed — plain Tab leaves the recorder |
| L12 | Open — note for future schema changes (bump `schema_version` for new enum values) |
| L13 | Fixed |
| L14 | Accepted — one worker while a modal dialog is open |
| L15 | Fixed — `hotkeyInUse` text says app-local shortcuts can't be detected |
