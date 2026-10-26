# Code review: screen-area capture, phase 4 (UI, settings, i18n, CSP)

Date: 2026-10-26. Scope: uncommitted `git diff` (19 files, +248/-67), excluding the unrelated plan.md, context.html and .claude/.env.example.

## Verdict
Ready to commit. No Critical or High findings. Every acceptance criterion is met, text-selection sessions are unchanged, and the TS types match the Rust serde names exactly. A few Medium/Low items are UX polish.

## Verification run
- `pnpm -C ui check`: 178 files, 0 errors, 0 warnings.
- `pnpm -C ui test`: 9 files, 39 tests pass. This includes the i18n key and placeholder parity tests.
- I checked the contracts against the Rust source by grepping it, not just against the plan text:
  - `SessionView`: `session_view.rs:66-100` gives `image`, `capture: "screen"`, `replaceBlocked: "screenArea"` and `defaultAction: "copy"` for screen.
  - `GeneralView`: `ipc/settings_commands.rs:31-53` gives `screenHotkey`, `screenHotkeyDefault` and `screenHotkeyActive`.
  - `HotkeySlot`: `hotkey_manager.rs:65-70` is camelCase `main`/`screen`. `hotkey_set` at `settings_commands.rs:190` takes `slot: Option<HotkeySlot>`, so the UI now always sending `slot: "main"` is valid.
  - History: `HistoryItemView` and `HistoryEntryView` in `ipc/history_commands.rs:28-62` are camelCase `screenArea`.
  - Refusal codes: `replaceNotForScreen` is in `session_store/apply.rs:89`, `screenUnavailable` in `session_view.rs:207`, and `imageNotSupported` in `provider_error.rs:125`.
- No IPC command was added. Only the optional `slot` argument on the existing `hotkey_set` is used.

## Acceptance criteria
| # | Criterion | Result |
|---|---|---|
| 1 | Thumbnail in the header, header stays draggable | Met. `selection-preview.svelte:22` has `draggable="false"`, and `.thumb` has `pointer-events: none`. The header uses `data-tauri-drag-region="deep"` (`popup-app.svelte:200`), so mousedown falls through to the drag region. |
| 2 | Commands and prompt work on screen; no Replace; Insert/Copy follow `pasteAllowed`; copy-only note shown | Met. `hasInput` is used in both `popup-session.svelte.ts:146` and `popup-app.svelte:270`. Replace is wrapped in `{#if !screen}`. The button reads "Insert" with Ctrl+Enter, and Enter uses `defaultAction` (copy). `capture.copyOnlyScreen` is shown when `!pasteAllowed`. |
| 3 | `imageNotSupported` shows a message and the settings button | Met (`error-text.ts:18`, `en/vi error.imageNotSupported`). |
| 4 | Screen hotkey group in General | Met. It is a snippet per slot, `slot` reaches `hotkeySet`, the saved notice is per slot (`notice.slot`), and the paused/inactive notes are per slot. |
| 5 | History marker | Met (`history-entry.svelte:53`). See M1 about how it looks. |
| 6 | CSP | Met. Only `img-src` gained `data:`, in both `csp` and `devCsp`. Nothing else was widened. |
| 7 | en and vi for every new string | Met. The parity test passes, and `tray.captureScreen` was already added in phase 3. |
| extra | `result-hints` | Correct and needed. Without it, `replaceBlocked: "screenArea"` would fall back to `refused.pasteNotAllowed` ("Pasting is not available…"), which is wrong for a screen session. For screen sessions in a spreadsheet, `insertBlocked` (`multiLineInCell`/`formulaInCell`, from `session_view.rs:134`) still shows the right hint. |

## Regression check: text-selection sessions
- **Replace, Insert below and Copy:** `screen` is false, so the markup is the same as before. The label is still `actions.insertBelow` and Replace is disabled under the same conditions.
- **Hints:** `blocked` reduces to `replaceBlocked ?? insertBlocked`, and the `interacted` hint is unchanged.
- **Placeholder:** `isScreen` is false, so the old selection → askSelection / askAnything logic applies.
- **Command list:** `hasInput` equals `!!selection` when `image` is null, and Rust only sets `image` for screen sessions. `runCommand`'s guard is equivalent to the old one.
- **Keymap** (`popup-app.svelte:43-88`): unchanged. Ctrl+Enter is still guarded by `pasteAllowed && !insertBlocked`, and Enter uses `defaultAction`.
- **Main hotkey recorder:** `slot` defaults to `"main"`. The aria-label is unchanged for main.
- **First-run guide** (`onboarding/*`): untouched. `GeneralView` only gained fields, so this is additive.

## XSS / CSP
- `markdown-renderer.ts`: `ALLOWED_TAGS` has no `img`, `ALLOWED_ATTR` is only `href`, `style` is forbidden, and `ALLOWED_URI_REGEXP` is `^https?://`. Markdown such as `![x](data:…)` has its `<img>` tag stripped whatever the URI. The existing test at `markdown-renderer.test.ts:17-19` asserts this.
- The only `{@html}` is `response-view.svelte:62`, and it is sanitized. The history window renders answers as text.
- `style-src 'self'` (release), plus the forbidden `style` attribute, means no CSS `url(data:)` can be injected.
- Conclusion: `data:` in `img-src` does not let answer markdown show images. The CSP applies to every window, but none of them renders untrusted HTML apart from the sanitized answer.

## Findings

### Critical / High
None.

### Medium
**M1 — `ui/src/history/history-entry.svelte:53`: the history marker looks like quoted selected text.**
- It renders as `<blockquote class="hint">Screen area</blockquote>`, the same element and style as `shown.input`.
- An entry about selected text that reads "Screen area" (or "Vùng màn hình") looks identical.
- The plan (step 6) called for a "small tag", and it is not a quotation either.
- Fix: render a tag, e.g. `<span class="tag">` styled like the popup `.tag`, optionally with an icon. Keep it where the input preview would be.

### Low
**L1 — `ui/src/popup/popup-app.svelte:19` vs `:56`: one name, two meanings.**
- The imported `hasInput(view)` means "selection or image".
- The keymap context key `hasInput:` in the same file means "prompt has text".
- Suggest renaming the helper to `hasContext` or `hasSubject`.

**L2 — `ui/src/settings/general-tab.svelte:91`: the paused note appears twice when paused, once per group.** It is harmless but noisy. You could show it once above both groups.

**L3 — `general-tab.svelte:79` and `hotkey-recorder.svelte`: some labels are ambiguous now that there are two hotkeys.**
- The main group is still titled just "Hotkey" next to "Screen area hotkey".
- Each group has its own "Change…", "Type it instead" and "Use default" buttons, with no accessible name tied to the group: the `section` has no `aria-labelledby`.
- Suggest adding `aria-labelledby` on each section, or a per-slot label.
- Renaming "Hotkey" is a product decision, so I left it as a question.

**L4 — `ui/src/popup/selection-preview.svelte:22`: "Screen area" is announced twice.** The thumbnail's `alt` and the status text right after it both say "Screen area". Consider `alt=""` (decorative), since the status already says it.

**L5 — `ui/src/popup/command-list.svelte:42`: misleading hint in one case.** In a session opened by the screen hotkey whose grab failed (`screenUnavailable`), commands are disabled with "Select text in the app to use commands". This is tolerable and was not in scope.

**L6 — Tests: two behaviours are untested, and one test is weak.**
- Hiding Replace and suppressing the hints are not tested. That logic lives in components, and the project has no component tests.
- `popup-session.test.ts` "has its own capture status" only asserts that the string is non-empty and differs from the selected status.
- Acceptable given existing conventions, but `isScreen`/`hasInput` are well covered while the button logic has no coverage.

**L7 — `history-client.ts`: `HistoryFull.screenArea` is declared but never read.** The UI uses `item.screenArea`. It is correct to the contract, just unused.

### Notes (no action)
- **Thumbnail size:** the thumbnail is 480 px on its long side (`sensitive_image.rs:18`). It is only re-sent on `refresh()`, which runs on state events, not on every chunk, so the IPC cost is negligible. Svelte does not reload the image when the string has the same value.
- **Header height:** the 40 px max-height makes the header ~24 px taller on screen sessions. The popup is fixed at 500 px with `overflow: hidden` and a scrolling answer, so nothing breaks.
- **Whitespace change:** removing the stray blank line in `popup-session.svelte.ts` is trivial and fine.

## Recommended actions
1. M1: make the history marker a tag rather than a blockquote.
2. Optional: L1 rename, L3 `aria-labelledby`, L4 `alt=""`.
3. Phase 5: run the manual release-build check from the plan (release CSP is only injected there): thumbnail visible, no CSP violation, header drag works with the thumbnail.

## Unresolved questions
- Should the main group title become "Main hotkey" (or "Text hotkey") now that there are two? This is product wording.
- For `imageNotSupported`, the primary button opens Settings and closes the popup, so the capture is lost. Meanwhile, the model picker in the same popup and then Retry fixes it without losing the capture. Keep the plan's choice of a settings button, or tell the user to pick a model in the popup?
