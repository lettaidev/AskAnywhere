# Code review: context + per-app rules (working tree, 2026-10-23)

Scope: all modified + untracked files listed by caller (core app_rules/*, markdown_to_sanitized_html,
command_catalog, settings/*, prompt_builder; platform capture/orchestrator/uia_*, app_display_name,
running_apps, clipboard_history_settings, clipboard_html_format/paste; src-tauri capture_flow,
paste_flow, session_store/*, session_view, hotkey_manager, settings_admin, ipc/*, build.rs,
capabilities, ACL tests; UI popup + settings tabs, i18n).
Method: static review (Read/Grep). Shell tool broken in this session (profile parse error on every
command), so `git diff`, fmt/clippy/tests/svelte-check were NOT re-run by me; caller reports all green.

## Verdict
Solid overall: consent gate, sanitizer, friendly name, ACL, serde compat all hold. One fail-open
in the Excel guard (High) and a handful of Medium gaps in guards that run on partial data.

## Critical
None.

## High

**H1. Excel ready-mode guard fails open whenever UIA did not answer.**
`grid_cell` is only set from a UIA read (`capture_orchestrator.rs:33,53-55`). `UiaWorkerPool::read_selection`
returns `None` with no worker yet (first press after start, `uia_worker_pool.rs:59-61`), during the 60 s
cool-down after any missed deadline (`:54-55`, `:70-73`), or on a dead worker; and UIA is skipped entirely
if the user sets Excel's capture to Clipboard only / Ctrl+Shift+C (strategy is user-overridable,
`app_rule_resolver.rs:25-28`). Then `grid_cell=false`, Ctrl+C still copies the cell, and
`replace_refusal`/`insert_refusal` (`apply.rs:163-171`) allow a multi-line Replace (spills into rows
below) and Insert below (Right moves to the next cell, Alt+Enter, Ctrl+V overwrites the neighbour).
Violates success criterion "Excel ready mode never overwrites neighbor cells".
Fix: make grid state tri-state (`Some(true)/Some(false)/None`) and fail closed for spreadsheet rules
when unknown; or detect on the clipboard path: Excel ready-mode copies add spreadsheet formats
(`Biff12`/`XML Spreadsheet`/`Csv`/`Link`) that an in-cell edit copy does not have.

## Medium

**M1. Object guard and paragraph-mark check use the truncated selection.**
`store_capture` keeps only `limit_input(text, max_chars)` (`session_store.rs:153-157`,
`text_limits.rs:13-17`); `replace_refusal` (`apply.rs:155-158`) and `ends_paragraph` (`:176-181`) look at
that cut copy, and Replace of a truncated selection is allowed. Word selection longer than the input
limit with a picture after the cut → Replace deletes the picture; the trailing-mark check sees the cut
end, not the real end. Fix: compute `has_object` / `ends_with_break` from the full text in
`store_capture` and store them as flags (also carry them in `SessionResult`).

**M2. Imported settings can loosen built-in safety rules.**
`merge` takes imported `app_rules` wholesale (`settings_import_export.rs:90-91`); `clean_app_rules`
checks only names/emptiness (`app_rule_settings.rs:93-101`). A shared file with
`"keepassxc.exe": {"blocked": false, "capture_strategy": "clipboardOnly"}` silently unblocks a password
manager; with no local provider the file's provider also becomes default (`:69-74`). Same file sets
`capture_uia_only=false` over a user's privacy choice (`:88`). Fix: on import, drop override fields that
relax a preset (`blocked: false` over a blocked preset, risk class away from Terminal), import
`capture_uia_only` only as `true`, or list such changes in `ImportView` for confirmation.

**M3. Latent deadlock: `register_all` holds `commands` across `register`.**
`hotkey_manager.rs:296-299` calls `shortcuts.register` (posts to the main thread and blocks) while
holding `self.commands`, and does not take `changing`. `set_paused` (`:306-319`) is documented to be
called off the main thread; then a command hotkey press on the main thread → `command_for`
(`:213-219`) → `commands.lock()` waits for the worker, which waits for the main thread. Startup is safe
only because registration runs inline on the main thread. Fix before wiring the tray toggle: snapshot
shortcuts, drop the lock, register, write back under the lock; take `changing` in `set_paused`.

**M4. Overriding a non-console terminal's risk class switches capture to Ctrl+C.**
`capture_flow.rs:49` sets `is_terminal` from the overridden rule; `capture_orchestrator.rs:76` picks
Ctrl+Shift+C only from `is_terminal || ClipboardCtrlShiftC`. TERMINAL preset uses `Auto`
(`builtin_app_presets.rs:19-26`). A user who sets WezTerm/Alacritty to "Other" (to allow paste) gets
Ctrl+C sent into the terminal on the clipboard fallback → interrupts the running program. Fix: derive
the copy chord from `preset_rule(exe).copy_only() || console class` (not the override), or have the
editor force Ctrl+Shift+C capture when a terminal preset's risk class is changed.

**M5. Rich Replace in Word: paragraph handling only on the plain text (unverified behaviour).**
`"\r\n"` is appended to `text` only (`apply.rs:91-93`); Word prefers the HTML payload (offered first,
`clipboard_paste.rs:135-146`), which always wraps a one-paragraph answer in `<p>…</p>`
(`markdown_to_sanitized_html.rs:65,85`). Possible outcomes: mark lost when the selection ended a
paragraph, or a mid-sentence Replace split into a new paragraph. Needs a manual Word/Outlook test; likely
fix: unwrap a lone top-level `<p>` and add the paragraph end in HTML only when `ends_paragraph()`.

## Low

- **L1. Stale hotkey sync race.** `sync_command_hotkeys` reads settings before `set_commands` takes
  `changing` (`settings_admin.rs:52-58` vs `hotkey_manager.rs:250`). Two concurrent changes (settings
  window + popup `clipboard_consent`) can apply the older list last. Fix: read settings inside the lock
  (pass a closure, or a sync mutex around read+apply).
- **L2. Imported command hotkeys not canonicalized.** Uniqueness is case-insensitive text
  (`command_catalog.rs:180-189`); import keeps raw text (`:333,345-347`). "Alt+Ctrl+T" and "Ctrl+Alt+T"
  both survive; one is silently inactive. Imported hotkey equal to the main hotkey is also kept inactive.
  Fix: parse+format (drop invalid/reserved/main) in `settings_admin::import` before merge.
- **L3. `app_display_name` soundness.** `VerQueryValueW` may convert ANSI resources in place (the reason
  `GetFileVersionInfoSize` over-allocates) but gets a pointer from `&[u8]` (`app_display_name.rs:77-84,
  99-103`), i.e. mutation through a shared borrow. `translations()` does not bound `len` to the block
  (`:92`) unlike `query_utf16`. u16 alignment relies on the allocator. Fix: `&mut [u8]`/`as_mut_ptr`,
  clamp `len`, buffer as `Vec<u32>`.
- **L4. Version-info file read on the main thread at hotkey time** (`target_window_info.rs:60` via
  `capture_flow.rs:44`). First press per exe (network share, AV scan) delays the popup. Fix: resolve in
  the capture worker or lazily in `start_run`.
- **L5. `begin_apply` vs view mismatch.** InsertBelow with nothing captured in a grid cell checks only
  `replace_refusal` (`apply.rs:85-88`) while the view reports `insertBlocked` (`session_view.rs:126-130`).
  UI blocks it; API inconsistent.
- **L6. `clipboard_consent` checks only the session id** (`session_commands.rs:144`), not that the
  session's capture is `Unsupported(ClipboardConsent)`; the main-thread close closure has no
  `ffi_guard!` (`:157-159`), unlike `capture_flow.rs:106`/`paste_flow.rs:152`.
- **L7. Formula injection in Excel ready mode.** A single-line answer starting with `= + - @` replaces
  a cell and becomes a formula; model output is untrusted (selection-borne prompt injection). Consider
  refusing/prefixing in grid-cell mode.
- **L8. Pinned lists are not validated on load/import** (`app_rule_settings.rs:93-101`); imported pins of
  custom commands dangle because custom commands get new ids (`command_catalog.rs:361`). Harmless (popup
  skips unknown ids).
- **L9. Forward compat:** an unknown enum value inside `app_rules` (newer build, hand edit) fails the whole
  `Settings` parse, not just that entry. Consider a lenient deserializer for `app_rules`.

## (a) Behaviours verified
- Consent before Ctrl+C: ack read at hotkey (`capture_flow.rs:88`), registry read in worker (`:99`);
  orchestrator returns `ClipboardConsent` before the only `clipboard_capture::capture` call
  (`capture_orchestrator.rs:69-77`; single caller, grep). UIA-only and UIA hits never need consent. Never
  imported (`settings_import_export.rs:82-91`, test `:113-139`). Revocable (`privacy-tab.svelte:76-87`).
- Sanitizer: Text/Html/InlineHtml all escaped (`markdown_to_sanitized_html.rs:29-31`); every tag comes from
  fixed `&'static str` tables (`:63-101`); the only attribute is `href`, written only if scheme is
  http(s)/mailto and the decoded URL is a substring of user text (`:105-112`), and it is escaped incl.
  quotes (`:43-45`); images skipped with nested content (`:20-27,39`); `Parser::new` without options (no
  tables/footnotes/math). CF_HTML fragment cannot contain `<!--` (escaped). No way to emit a
  non-allowlisted tag/attribute or javascript:/data: href found.
- Friendly name: `TargetWindow` has no title field; `app_name` from `FileDescription` or exe stem
  (`target_window_info.rs:60`, `app_display_name.rs:29-45`); running apps read only
  `GetWindowTextLengthW` (`running_apps.rs:75`); label filtered to 40 safe chars (`prompt_builder.rs:132-139`).
- Overrides: diff-only save (`app_rule_settings.rs:65-85`), name/pins/count checks (`:17-61`), clean on
  load (`settings_schema.rs:133-134`) and import; console windows forced Terminal unless blocked
  (`app_rule_resolver.rs:29-36`); presets/pins match spec (`builtin_app_presets.rs:73-110`).
- Rich only for generated answers in Rich apps, paste only (`apply.rs:102-103`); inputs = selection + user
  turns only (`:185-197`).
- Word guard: U+FFFC refuses Replace only (`apply.rs:154-162`), Insert/Copy allowed (test
  `session_store_tests.rs:287-301`); trailing mark not in Chat/grid (`apply.rs:176-182`).
- Excel (when detected): `DataItem` focus → grid (`uia_capture.rs:76-77`); multi-line/tab Replace and
  Insert refused; Enter default falls back to copy (`session_view.rs:126-136`); popup Ctrl+Enter honours
  `insertBlocked` (`popup-app.svelte:66`).
- Command hotkeys: Pressed-only, unknown/unregistered shortcuts ignored (`hotkey_manager.rs:332-344`);
  same session/busy rules; blocked apps get no command (`capture_flow.rs:76-81`); command starts after
  stored capture (`:175-177`); paused ⇒ store only; never equal to main (`:266`); synced on every
  `settings_admin::change`/`applied` and at startup (`lib.rs:194`, after `register_all`). No deadlock in
  current code paths: all settings commands are async (`settings_commands.rs`, `app_rule_commands.rs`,
  `clipboard_consent` async), `set_commands` never holds `commands` while registering.
- ACL: new commands in `build.rs:36-41`, capabilities split as stated, ACL test lists updated
  (`ipc_acl_tests.rs:21,44-48`).

## (b) Touchpoints
No regression found in session_store runs/restore (`restore_result` carries `grid_cell`/`pinned`,
`apply.rs:122-138`), paste_flow (HTML passed through, `paste_flow.rs:66-69`), settings_admin
`set_hotkey` (refuses command hotkeys, `settings_admin.rs:117-122`), import (hotkey rollback intact),
command_catalog save/restore/import, prompt_builder, uia pool.

## (c) Contracts
Intentional additions: `SessionView.replaceBlocked/insertBlocked/pinned`, `captureDetail
"clipboardConsent"`, `CommandSettingsView.hotkey/hotkeyActive`, `CommandInput.hotkey` (serde default),
`SettingChange` shareAppName/captureUiaOnly/clipboardHistoryAck. New settings fields covered by
struct-level `#[serde(default)]` (`settings_schema.rs:19`), `CommandEntry.hotkey` defaulted; schema stays 1.
TS types match Rust field names (`settings-client.ts`, `ipc.ts`).

## (d) Patterns
ffi_guard on the new `EnumWindows` callback; SAFETY comments on all new unsafe; errors as codes; no
user text in new logs; parking_lot; writes via `settings_admin::change`; en/vi key counts equal (289/289).
Exceptions: L6 (missing ffi_guard in a run_on_main_thread closure).

## (e) Lint/type/build
Not re-run (shell broken). Caller-reported: fmt, clippy -D warnings, core 112 / shell 51 / platform 15
tests, `pnpm -C ui check` 0/0, `pnpm -C ui test` 32 all pass.

## Unresolved questions
1. Does Word's clipboard CF_UNICODETEXT contain U+FFFC for inline pictures? If not, the object guard only
   works on the UIA path (Word falls back to Ctrl+C during UIA cool-down) — same fail-open shape as H1.
2. In Excel *edit* mode, is the UIA focused element really not `DataItem`? If it is, edit-mode multi-line
   Replace/Insert below are wrongly refused (success criterion "edit mode stays in cell").
3. Should import be allowed to unblock password managers / clear `capture_uia_only` (M2) — product call.
4. Word/Outlook rich Replace paragraph behaviour (M5) needs a manual test.

## Disposition (main, 2026-10-23)

| # | Action |
|---|---|
| H1 | Fixed: grid state is three-valued (`Captured.grid_cell: Option<bool>`); unknown in a spreadsheet (`is_spreadsheet`: EXCEL.EXE) = selected cell → multi-line/tab Replace and Insert below refused. Tests: Excel unknown refused, Notepad unknown allowed |
| M1 | Fixed: `has_object` / `ends_with_break` computed from the full selection in `store_capture` (before the cut), carried in `SessionResult`. Test with object after the cut |
| M2 | Fixed (safety-tightening, no user decision reversed): import drops overrides that unblock a blocked preset or un-terminal a terminal preset (`AppRuleOverride::relaxes`); `capture_uia_only` only ORed in. Tests |
| M3 | Fixed: `register_all` collects pending shortcuts, releases the `commands` lock while registering |
| M4 | Fixed: built-in terminal presets stay terminals whatever the override (resolver), so Ctrl+Shift+C + Copy-only always. Test |
| M5 | Fixed for the split risk: a one-paragraph rich answer replacing text inside a paragraph is pasted without `<p>` (`inline_single_paragraph`); whole-paragraph Replace keeps `<p>`. Manual check stays (test report #3) |
| L1 | Fixed: `set_commands` reads the wanted list under `changing` |
| L2 | Fixed: import normalizes command hotkeys through the shell parser (`normalize_command_hotkeys`), invalid/main/duplicate dropped |
| L3 | Fixed: u16-aligned block, lent mutably, every value bounds-checked against the block (no raw slices) |
| L4 | Accepted: cached per exe path; first lookup per app only |
| L5 | Accepted: UI disables Insert below via `insertBlocked`; harmless |
| L6 | Fixed: `asks_clipboard_consent` (session waiting for the answer), `ffi_guard!` on the main-thread closure. Test |
| L7 | Fixed: selected cell refuses an answer that starts like a formula (`= + - @`, not a number) → `formulaInCell`. Test |
| L8 | Fixed: `clean_app_rules` dedupes and caps pins at 9. Test |
| L9 | Accepted: same as the phase 5 schema note (new enum values need a schema bump) |

Unresolved 1 (Word U+FFFC on the clipboard path) and 2 (Excel edit-mode focus type) moved to
the test report's manual round; 3 resolved by M2 fix.

2026-10-23: L6 superseded — the user dropped the clipboard-history question, so
`clipboard_consent`, `asks_clipboard_consent` and `clipboard_history_ack` were removed.
