# Code review — phase 3 (shell: hotkey slot, tray, flow, session) — 2026-10-26

Scope: uncommitted diff in src-tauri + platform `capture.rs` (~400 LOC changed, 5 new files).
Static review only. Cargo was not re-run: the caller reported fmt/clippy/75 tests green.

## Overall
The core flow is solid. Seq checks, the `Selecting` gate in `store_screen`, cancel through
`RegionRequest` on clear/begin/event(Close), and work-token release on every worker path
(panic, early cancel, spawn failure, ui-not-ready, blocked) all hold. I found no problem with
privacy or with additive IPC/ACL. The main problem is that the hotkey precedence
(main > command > screen) is applied the opposite way in the **edit** and **import** paths.

## High
1. **Import silently deletes an existing command hotkey that equals the screen hotkey (upgrade case).**
   `settings_admin.rs:187-191`: `normalize_command_hotkeys` runs on the *whole* command list
   (`command_catalog.rs:180`). It filters `*s != screen` even when the screen slot is inactive
   because a command already holds that key.
   Scenario: user had command X = Ctrl+Alt+Shift+Space before upgrading. At startup the screen
   hotkey gives way (`screen_waiting`), as designed. The user imports any settings file. X's
   hotkey is set to `None` and saved, the sync unregisters it, and the screen hotkey takes the
   keys. This contradicts "nothing the user set before stops working", and the loss is
   persisted. The same happens to a file exported by an older version that uses that key.
   Fix: drop only when the key is not already held by a command. For example, filter on
   `screen` only if `hotkeys.is_active(Screen) || !hotkeys.holds_command_hotkey(screen)`, or
   keep hotkeys that the same command id had in `before`.

## Medium
2. **Editing a command whose hotkey holds the inactive screen key fails with `hotkeyTaken`.**
   `settings_admin.rs:90`: `shortcut == hotkeys.screen()` is checked unconditionally. Upgrade
   user from item 1 renames command X (hotkey unchanged) and Save is refused. Same root cause.
   Fix: allow it when the command's currently saved hotkey is already this shortcut, or when
   `holds_command_hotkey(shortcut)`.
3. **The view and apply disagree on Insert for spreadsheet screen sessions.**
   `session_view.rs:131-137`: screen sessions report `insertBlocked = insert_refusal()`, which
   is `"insertInCell"` whenever `grid_cell`. `store_screen` sets `grid_cell` to true for Excel.
   But `apply.rs` sends screen InsertBelow through the nothing-selected arm, which checks
   `replace_refusal()`: single-line is allowed, multi-line is `multiLineInCell`.
   Scenario: Excel in front, screen area, one-line answer. The view says Insert is blocked
   (phase 4 UI would disable it), while the backend would paste it at the caret. The plan's
   test intent is "multi-line Insert refused (`multiLineInCell`)".
   Fix: for `is_screen()` use `(Some("screenArea"), s.replace_refusal())`.
4. **An import that frees the screen key from the main hotkey leaves the screen hotkey off until the next settings change or restart.**
   `settings_admin.rs:196-215`: the sync runs inside the merge `change()`, *before*
   `apply_hotkey(Main, …)`. When the apply succeeds, nothing re-syncs.
   Scenario: main = Ctrl+Alt+Shift+Space (screen waiting). The imported file sets main to
   Ctrl+Alt+K. Main moves, but `screen_waiting` stays true and the screen key is never
   registered.
   Fix: call `sync_command_hotkeys(app)` (or the screen retry) once after the loop when any slot
   changed. `set_hotkey` does not have this problem: its save goes through `applied()`.

## Low
5. **The tray `ForceClose` path reopens at once** (`screen_capture_flow.rs:59-62`). The hotkey
   `ForceClose` only hides. The tray path hides, then claims a new token and starts a grab while
   the stuck run (possibly a capture with `capture_key_guard` armed) is still alive. A swallowed
   Esc would leave right-click/hotkey as the only way to cancel. Suggest: on `ForceClose`, hide
   and stop, as the hotkey does.
6. **Latency logs include the drag time.** `hotkey_at` (`screen_capture_flow.rs:71`) feeds
   `popup visible`, `popup shown show_ms` and `FrameTiming` "popup first frame". All of them
   measure hotkey → popup *including the user's drag*, which skews the perf numbers. The
   "≤ 500 ms after release" check can only use grab_ms/encode_ms. Suggest re-stamping
   `PopupState.hotkey_at` in `finish` before `show_reserved`.
7. **The startup fallback `register_all` can mis-assign a key** (`lib.rs:288-294`,
   `hotkey_registration.rs:72-85`). Case: no tray, the saved main fails to register, and the
   user's custom screen hotkey == the default main (Ctrl+Alt+Space). The second `register_all`
   fails to register main, then `register_screen_if_free` sets `waiting = true` but leaves
   `screen_slot.registered = true` and the OS registration in place. A later screen change
   unregisters the key main dispatches on. Rare. Fix: when `taken` and registered, unregister
   and clear the flag.
8. **A rapid re-press can grab the old overlay into the frame.** The grab
   (`screen_capture_flow.rs:148`) runs before `select_region` waits for the one-overlay slot.
   Sequence: press → overlay A, press → Close (WM_CLOSE posted), immediate press → B grabs
   while A may still be painted. Unlikely at human speeds, but it touches the acceptance item
   "overlay never in the image". Option: a platform helper that waits for the slot to be free
   before grabbing.
9. **DRY / API surface.** `capture_flow::show_refusal` (`capture_flow.rs:121-138`) is a parallel
   copy, not an extraction: the plan said to extract it from the blocked/no-target branches, and
   `capture_flow::start` still has its own. `HotkeyManager` has overlapping accessors:
   `main()`/`screen()`/`shortcut(slot)`, `is_registered()`/`is_active(slot)`,
   `set_initial`/`set_initial_slot`. Not bugs.
10. The `settings_commands.rs:1-3` module doc is wrapped badly ("hotkeys, the\n//! command list").

## Plan conformance (a)
- Steps 1–12: implemented. Cancel is done through the session's `RegionRequest` (`clear` /
  `begin*` / `event(Close)`) rather than `hide_with → cancel_overlay()`. That is equivalent and
  covers every hide path, including recovery, Quit and paste hide.
- Spec inconsistency: phase step 2 and the test list say "`set_commands` never registers
  `== screen` if the screen slot is registered" and "command hotkeys never take a registered
  screen". The implementation does the opposite (a command wins and the screen gives way).
  This is correct per the requirement (main > command > screen) and needed for the startup
  order (`register_all` runs before `sync_command_hotkeys`). The phase file text should be
  fixed.
- Test gaps:
  - No test that the screen hotkey is not registered when it equals **main**, or that it
    registers after main moves (the `register_screen_if_free` main branch).
  - No dispatch test for a screen press while the popup is open → Close, or while busy →
    Ignore. Covered only through the shared `on_press`.
  - The import/save_command precedence paths (items 1, 2, 4) are untested. They need an
    AppHandle; the filter logic could be extracted as a pure helper.
- The session-store test list is fully covered (`screen_tests.rs`).

## Regressions (b): none found
- The `show_inactive` = reserve + show_reserved split keeps the old semantics for
  `capture_flow` and `paste_retry`: popup-missing → `end_session`; show failure → hide.
  `visible_ms` is now an `Option` field (logging only).
- Onboarding `hotkey_set` with no slot → Main, unchanged, plus a new `hotkeyTaken` when the key
  equals the screen hotkey. The existing message says "main hotkey or another command" (i18n
  is phase 4).
- Pause/resume, Quit (`stop_work` closes Selecting → cancel; the token is held only during the
  grab), recovery (`hide` → clear → cancel), and paste-retry `restore_result` (image kept,
  region None) are all fine.

## Concurrency (c): verified OK
- Second press during the grab or the tray settle → Ignore (token held). During the overlay →
  Close → `event(Hotkey)` cancels the request → hide → `end_session`. The late `Cancelled` →
  `close_session(seq)` is a no-op because the id no longer matches.
- `finish` into a newer session: `store_screen` needs the same id **and** `Selecting`, and
  `show_reserved` checks `seq`. Stale results are dropped.
- Token: `end_work` runs after the grab and again after the worker (idempotent). Spawn failure
  → `end_work` + `close_session`. Early cancel → the outer `end_work`.
- `popup_open`: every end path reaches `hide_with` → `end_session` (Cancelled, Close, failed
  show). When `run_on_main_thread` fails, the session stays Selecting with popup_open; the
  next press closes it (Close effect).
- `foreground_changed` while Selecting is ignored by the table, so the overlay closing to the
  target does not set `interacted`.

## Registration (d)
- Startup order (screen first, a command takes it in `set_commands`), pause (both flags
  cleared, resume recomputes), and change(Screen) while waiting (old key not unregistered
  because the flag is false; stale `waiting` self-heals on the next sync) are correct. The
  only exceptions are items 4 and 7.

## Privacy (e): OK
- Logs carry metadata only (w/h/bytes/format/ms, `image` bool). `Outcome` has no Debug.
  `ScreenImage` Debug is redacted.
- History has `screen_area` only. Image runs use `image_prompt_builder` with no app name;
  regenerate and follow-up clone that request.

## Contracts (f): additive
- New SessionView `image`, plus `selecting` / `screen` / `screenUnavailable` / `screenArea`.
- `hotkey_set(slot?)`, new GeneralView fields, history `screenArea`.
- Capabilities, `build.rs` and the ACL tests are unchanged.

## Recommended actions
1. Fix items 1 and 2 (one rule: the screen key yields to an existing command hotkey in every
   path), and add a unit test for the filter.
2. Fix item 3 (screen sessions use `replace_refusal` for `insertBlocked`).
3. Fix item 4 (re-sync after the import's hotkey loop).
4. Optional: items 5–8. Update the wording of phase-03 step 2 and the test list.

## Unresolved questions
- Screen-failure sessions (`screenUnavailable`) send typed prompts *with* the foreground app's
  name (text path). Is that OK, or should "no app name for screen requests" also cover failed
  screen sessions?
- Should the tray `ForceClose` reopen (current) or only hide like the hotkey?

Status: DONE_WITH_CONCERNS
Summary: The flow, state machine, token handling, privacy and contracts are sound. The hotkey
precedence is applied the wrong way in import/save_command (it can silently strip an existing
command hotkey), and the view/apply disagree on Insert for spreadsheet screen sessions.
Concerns/Blockers: Items 1–4 should be fixed before committing phase 3.
