# Code review: Insert-below paste fix + modern UI redesign

Date: 2026-10-23. Reviewer: code-reviewer subagent. Static review only.

## Scope

- Paste fix: `crates/askanywhere-platform/src/windows/clipboard_paste.rs`, read with `paste.rs`, `keyboard_input.rs`,
  `clipboard_owner_window.rs`, `target_window_info.rs`, `src-tauri/src/paste_flow.rs`, `paste_retry.rs`.
- Redesign: `ui/src/popup/*`, `ui/src/lib/{icon.svelte,theme.css,popup-keymap.ts,i18n/*}`, `ui/src/settings/{settings-app.svelte,settings-form.css,providers-section.svelte,commands-tab.svelte}`,
  `ui/src/history/history-app.svelte`, `ui/src/onboarding/onboarding-app.svelte`, `frameless_window.rs`,
  `popup_window.rs`, `popup_recovery.rs`, `tauri.conf.json`, `capabilities/*.json`, `ipc_acl_tests.rs`,
  `tools/third-party-notices.mjs`, `tools/vendored-licenses/lucide-LICENSE.txt`, docs.
- **Limitation:** the Bash tool failed for every command (`-c: line 186: unexpected EOF` from the shell profile).
  So: no `git diff HEAD`, no `pnpm -C ui check` / `pnpm -C ui test`. I reviewed the current files against the task
  description, not against a real diff. Anything flagged "vs HEAD" is **unverified**.
- Tauri behavior checked against the vendored source `tauri-2.12.4/src/window/scripts/drag.js` and `window/plugin.rs`
  (Cargo.lock pins tauri 2.12.4).

## Overall

The paste split is a real safety improvement. The old single batch could deliver Ctrl+V to whatever window came to
the front after Enter. Now each batch gets a foreground and focus check right before it is sent. The clipboard is
restored on every early return after `offer` (lines 73-117). I found no path where keys go to another window after
a check fails. The outcome mapping does prevent a double newline, but it creates a silent-loss path (H1).

The redesign keeps the keymap, `data-command-list`, setup, locked, notice, truncated, hint and link-confirm paths. There
are no inline styles or scripts, so the CSP holds. The IPC change is the one intended permission. Main UI defects:
the advertised drag handle does not drag when you click its icon (M2), and some token and accessibility drift.

## Critical

None found.

## High

### H1. Line break sent, paste aborted → answer silently lost (no popup, no notice, ambiguous log)
- Code: `clipboard_paste.rs:102-117`. It returns `FocusMovedAfterSend` when `newline_sent` and the Ctrl+V is skipped
  (target not in front) or `send` fails. `paste_flow.rs:135-139`: `nothing_sent()` is false, so there is no
  `show_again`. `FocusMovedAfterSend` also has no `notice.*` key and no other handling. The popup is already hidden and
  the session cleared (`hide_popup` → `popup_window::hide` → `SessionStore::clear`).
- Failure scenario: the user runs Insert below in a dialog or form field. Enter fires the default button (dialog
  closes), or it moves focus to another child of the same window, and `is_in_front` also compares the focused child
  (`target_window_info.rs:88-93`). The user then sees a stray blank line and no answer. The popup is gone and nothing
  explains what happened. The answer survives only if History is on. The log entry `outcome=focusMovedAfterSend` looks
  the same as "Ctrl+V sent, may have landed", so support cannot tell the two cases apart.
- The old semantics of `FocusMovedAfterSend` were "paste keys sent, maybe landed". Here the paste was certainly *not*
  sent. The doc on `paste.rs:26-28` is now wrong.
- This is the stated design choice ("no retry popup"), so here is the trade-off rather than a reversal:
  - Option A (recommended): add a new outcome (e.g. `PasteOutcome::LineBreakOnly`). It keeps `nothing_sent() == false`,
    so the retry path never resends the newline. In `paste_flow`, call `paste_retry::show_again` with a new
    `notice.lineBreakOnly`, e.g. "A new line was added but the answer wasn't pasted. Use Replace to paste it at the
    cursor, or Copy." After Right+Enter the selection is collapsed, so Replace pastes at the new line with no second
    newline. Log it as its own outcome.
  - Option B: keep the current behavior, but at least log `newline_only=true` and fix the `paste.rs` doc. The answer
    is still lost.
  - Option C: on this path, put the answer on the clipboard as a normal copy (`clipboard_paste::copy`) instead of
    restoring the old clipboard, and tell the user. This conflicts with the "clipboard always restored" contract, so
    it needs the user's call.

## Medium

### M1. The newline now goes out with no settle after the foreground handoff (timing change, unverified)
- `clipboard_paste.rs:70-94`. At HEAD (per the task description) the order was offer → 100 ms settle → clipboard-free
  wait → in-front check → one batch, so Right+Enter arrived ≥100 ms after `is_in_front` first held. Now Right+Enter is
  sent right after `offer`, a few ms after `wait_until(FRONT_WAIT, is_in_front)` first succeeds. The comment on
  lines 68-69 says the target restores its focused child asynchronously. When the recorded focus is the top-level
  window itself (WPF, some WinUI/UWP, Chromium hosts), the check passes immediately, while the app's internal logical
  focus or caret may not be restored yet.
- Possible failure: Right/Enter is handled by the frame and not the editor, so the caret is wrong or Enter does
  something else. Then Ctrl+V pastes at the old selection, replacing it. Insert below silently becomes Replace.
  Verified only for Windows 11 Notepad.
- Fix: keep a short settle (e.g. 30-50 ms) before the newline batch, then re-check `is_in_front`. Or verify by hand
  in Word, Outlook (classic and new), Chrome/Edge textarea, VS Code, a WPF app and Excel F2 edit mode before release.

### M2. The advertised drag handle does not drag when you click the icon
- `popup-app.svelte:164-166`: `.mark` has `title="Drag to move"`, `cursor: grab` and a bare `data-tauri-drag-region`.
  In tauri 2.12.4 `drag.js:51-70`, a bare attribute drags only if the element itself is `composedPath()[0]`. SVG
  elements fail `instanceof HTMLElement` and are skipped. A click on the sparkles icon (most of the handle) therefore
  returns false, and only the 9 px padding above it drags.
- The same happens for the lock icon in the locked headline (`:175-176`), the file icon in the preview
  (`selection-preview.svelte:19-21`), and the `.copy-only` / `.dot` spans, which have no attribute and do not drag.
- Fix: use `data-tauri-drag-region="deep"` on `.mark` and on the `.context` section. Neither has interactive children,
  and clickable elements still block a `deep` drag. Alternatively, add `pointer-events: none` to `.icon` inside drag
  regions.
- Checked: the textarea, the × button, command chips and the answer are not affected. Clickable tags block drag, and
  the answer and chips sit outside any drag region, so text selection in the answer still works.

### M3. Stopped (or done) with an empty answer: no answer area, no actions, misleading footer (unverified vs HEAD)
- `popup-app.svelte:27`: `showAnswer = answer !== "" || error || streaming`. If the user presses Esc while the model
  is "Thinking…" (before the first piece), the state is `stopped`, the answer is "" and there is no error, so
  `showAnswer` is false. The result:
  - `ResponseView` (with "Stopped") is not rendered.
  - `ResultActions` (Retry/Regenerate) is not rendered.
  - `CommandList` is hidden (only shown in `ready`).
  - The empty state says "Pick a command or ask anything" and the footer advertises "↵ Send" and "Alt+1…9 Command".
    Neither works: in the stopped state, Alt+N does nothing and Enter with no text triggers `applyDefault`, which is
    refused with `refused.noAnswer`.
  - Ctrl+R still works, but nothing tells the user about it.
- Fix: base it on state, e.g. `showAnswer = session.state === "streaming" || session.finished || !!view?.error`.

### M4. Keyboard focus is lost after send or command, so a follow-up needs a mouse click (unverified vs HEAD)
- `popup-app.svelte:184` disables the textarea during streaming/applying, and `:217` unmounts the command chips once
  the state leaves `ready`. Either way the focused element goes away. Nothing focuses `input` again when the answer
  finishes (only `onPopupShown` and window `onfocus` do).
- Result: in a "keyboard-only flow", the follow-up prompt cannot be typed without clicking. Enter, Ctrl+R and
  Ctrl+Shift+C still work through the window listener.
- Fix: an `$effect` that calls `input?.focus()` when `session.finished && session.focused`. Alternatively, use
  `readonly` and not `disabled` so focus is kept.

## Low

- **L1. Hard-coded colors in components**, against `docs/code-standards.md:56-57`:
  - `#ffffff` in `popup-app.svelte:426`, `response-view.svelte:134`, `settings-app.svelte:174`,
    `history-app.svelte:122`, `onboarding-app.svelte:111`, `settings-form.css:160` and `:208`.
  - `rgb(99 102 241 / 25-30%)` in `popup-app.svelte:429`, `response-view.svelte:137`, `onboarding-app.svelte:114`.
  - Fix: use `--on-accent` and add an `--avatar-shadow` token.
- **L2. Double-click on a drag region** invokes `plugin:window|internal_toggle_maximize` (`drag.js:103-104`). It is
  not granted, so the call is denied and the promise rejection goes unhandled in the console. No functional effect.
  Do not grant it; just be aware of the noise.
- **L3. ACL test is too narrow.** `ipc_acl_tests.rs:281-293` checks only `"other"`. Add settings, history and
  onboarding as denied, matching the file's other tests. The capability files currently grant no `core:window` to
  those windows, which is correct.
  - Separately: core window commands accept an optional `label`, so the popup could `start_dragging` another window.
    That only works while the mouse button is held, so it is negligible.
- **L4. Docs drift:**
  - `docs/system-architecture.md:164` still says "one `SendInput` batch".
  - `paste.rs:26-28`: the `FocusMovedAfterSend` doc no longer covers the newline-only case (see H1).
  - `docs/app-compatibility-matrix.md` may need an Insert-below note. Not checked.
- **L5. Outcome mapping has no tests.** The new tests check only how the key batches are built. Nothing tests the
  `newline_sent` → outcome table. Extracting a pure `abort_outcome(newline_sent, fallback)` would let it be tested.
- **L6. Modifier pressed during the settle.** `wait_all_keys_up` runs once, then 100-400 ms pass before Ctrl+V. If the
  user presses Alt or Shift in that window, Ctrl+Alt+V (Paste Special in Office) or Ctrl+Shift+V fires. The gap
  existed before, but now user keystrokes can also land between the newline and the paste. Fix: re-check
  `!MODIFIERS.any(is_down)` right before the Ctrl+V batch, with the H1 outcome if it fails.
- **L7. Partial newline batch.** If `SendInput` inserts only Right, `send` returns false → `RefusedUnsafe` → retry
  sends Right again, and the caret moves one character too far. Rare (input blocked mid-batch).
- **L8. Windows High Contrast.** The `appearance: none` switch checkboxes (`settings-form.css:127-162`) show their
  state only through background colors, which forced-colors mode overrides. The field focus ring is a `box-shadow`
  (`:117-120`), which forced colors removes. Add `@media (forced-colors: active)` fallbacks.
- **L9. Contrast and focus visibility.**
  - Dark `--fg-3 #71717a` on `--card-2 #141416` is about 3.9:1 for 10-11 px footer and kbd text, below WCAG AA.
  - The prompt textarea has `outline: none` and no focus style (`prompt-input.svelte:44`).
- **L10. Tooltip size.** `selection-preview.svelte:19` sets `title={view.selection}`, the full selection of up to 100k
  characters, as a native tooltip. Check against HEAD.
- **L11. `isDefault` marking.** In `result-actions.svelte`, `isDefault` covers replace and copy only. When a
  command's default is Insert below, no button is shown as primary and none shows ↵, yet Enter inserts below.
- **L12. Coupling.** `frameless_window.rs:17` borrows `target_window_info::hwnd`, an unrelated module. Acceptable;
  a shared helper in `platform_types` would be cleaner.

## Verified OK

- (a) Each send is preceded by an `is_in_front` check (`:84`, `:102`). On all exits after `offer`, `restore` runs,
  except `PayloadRead::Lost`, which existed before (someone else owns the clipboard). Newline sent →
  `nothing_sent() == false`, so `show_again` never re-offers, and there is no double newline (apart from L7).
  Failure before the newline → `TargetChanged` / `RefusedUnsafe` → retry, which is correct.
- (c) `popup.json` adds only `core:window:allow-start-dragging`. No other capability file grants `core:window:*`.
- (d) `frameless_window::prepare`:
  - It has a SAFETY comment, and the attribute pointer and size are correct (4-byte enum).
  - Windows 10 failure is ignored by design, and the `SetWindowPos` error is logged.
  - It is called on the main thread from `popup_window::init`, at startup (`lib.rs:258`) and after a rebuild
    (`popup_recovery.rs:99`).
- CSP:
  - No `style=`, `style:`, `.style.` or inline script in `ui/src`.
  - Icons are inline SVG attributes, and Svelte CSS is emitted as files (no `css: "injected"`).
- Keymap and features:
  - `popup-keymap.ts` and `popup-session.svelte.ts` are not modified.
  - `data-command-list` is kept on the chips.
  - Still wired: Esc stops while streaming; Retry/Regenerate (button and Ctrl+R); follow-up placeholder; setup screen
    (Enter/Esc); locked status; click-to-focus hint; truncated note; notices; `replaceCopies` and blocked hints; link
    confirm.
  - The `insertBelow` key guard matches the button's disabled logic.
- Settings, history and onboarding:
  - Tabs keep the ARIA tablist pattern with arrow/Home/End keys.
  - The delete, reset and restore confirms are intact.
  - When labels are hidden below 560 px, `title` still gives an accessible name.
- Lucide ISC + Feather MIT license is bundled through `third-party-notices.mjs:53-54`.

## Recommended actions (priority)

1. H1: choose option A, B or C with the user. A is recommended.
2. M1: add a small pre-newline settle, or run the manual Insert-below matrix across app types.
3. M2: `data-tauri-drag-region="deep"` on `.mark` and `.context`.
4. M3 and M4: base `showAnswer` on state, and focus the prompt again when the answer finishes.
5. L1, L3, L4, L6: small follow-ups.
6. Run the gates that were not run here: `pnpm -C ui check`, `pnpm -C ui test`, `cargo clippy -D warnings`,
   `cargo test` (incl. `only_the_popup_may_start_dragging`).

## Metrics

- Type coverage, test coverage, lint: **not run** (shell unavailable).

## Unresolved questions

1. At HEAD, did the popup show the answer area or actions for stopped/empty answers (M3)? Was the textarea already
   `disabled` while streaming (M4)? This could not be checked without a diff.
2. Is losing the answer on a newline-only abort accepted product behavior (H1), or should the popup come back?
3. Was Insert below tested in apps other than Windows 11 Notepad after the reorder (M1)?

Status: DONE_WITH_CONCERNS
Summary: The paste split is safe: no keys go to the wrong window and the clipboard is always restored. But a
newline-only abort silently loses the answer (H1), and the newline now goes out without the old settle (M1). The
redesign keeps its features, but the drag handle does not drag from its icon, and there are stopped-state and focus
gaps.
Concerns/Blockers: The shell was unavailable, so there was no git diff and no pnpm/cargo checks. HEAD comparisons are
unverified.
