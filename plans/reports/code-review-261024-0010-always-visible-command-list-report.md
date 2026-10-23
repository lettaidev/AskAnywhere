# Code review: always-visible command list

Plan: `plans/261023-2358-always-visible-command-list/plan.md`
Scope: `ui/src/popup/popup-app.svelte`, `ui/src/popup/command-list.svelte`,
`ui/src/lib/popup-keymap.ts`, `ui/src/lib/popup-keymap.test.ts` (only these hunks).
Read-only review: Read/Grep, no gates re-run (Bash unavailable). I relied on the gate results the caller reported.

## Verdict
No blocking issues. Acceptance met. The Rust contract was verified independently:
- `runs.rs::start_run`: `RunKind::Command` resets `default_action`, `rewrite`, `command`, `prompt`, `answer`, `error`, and bumps `run`.
- `session_state_table.rs:91`: `Run` is allowed from Ready/Done/Failed/Stopped.
- Streaming and Applying refuse with `busy`.

Paste safety holds:
- After a 2nd command, Enter uses that command's `defaultAction`, and `rewrite` follows the new command.
- `interacted` stays session-wide, so Replace still downgrades to Copy (`apply.rs:85`).
- An Enter pressed before the refresh lands (local state still `done`) is refused by Rust (Streaming ignores Apply), so the old answer cannot be pasted.

Contracts:
- No IPC/Rust/public contract change.
- The `busy` prop is internal and has one caller.
- Docs already reflect the behavior (`docs/system-architecture.md:144-146`).

## Critical / High
None.

## Medium
None.

## Low
1. **Focus after a mouse click on a chip now relies on WebView2 dropping focus from a disabled button.**
   - Before the change, the list unmounted on `streaming`, so focus always went to body. The `$effect` (popup-app.svelte:97-101) then refocused the prompt on `done`.
   - Now the clicked chip stays mounted and only becomes `disabled`.
   - Failure mode, if focus did NOT drop: on `done` the effect skips refocus (the active element is inside `button`/`[data-command-list]`). `onButton` is then true, so Enter is not `applyDefault`. The browser's native activation re-clicks the chip and re-runs the command instead of applying.
   - The existing comment ("disabled while an answer streams, which drops its focus") is empirical evidence that Chromium focus fixup applies here, so this is likely fine.
   - Not covered by the reported manual run: Alt+2 and typed prompts never focus a chip.
   - Verify in the real app: click a chip with the mouse in `done`, wait for the answer, press Enter. Expected: default apply, not a re-run.
2. **Alt+digit while a follow-up is typed (finished state) leaves the typed text in the prompt.**
   - The command replaces the answer and the follow-up thread.
   - On the new `done`, Enter sends the stale text as a follow-up to the new answer instead of applying it.
   - The text is visible and the same pattern already exists in `ready` (text + Alt+N). It is low-risk, but it is newly reachable after an answer.
   - Optional fix: in the `"command"` case, clear `prompt` once the run starts. Or accept as is.
3. **Test comment is misleading** (popup-keymap.test.ts:46-47).
   - "A follow-up being typed keeps its digits" is asserted with `inCommandList: false`, where `hasInput` plays no part. The real guard is "plain digits only in the list".
   - The newly reachable case (Alt+digit with `hasInput: true` in `done` gives `command`) is not pinned.
   - Nit: assert that case explicitly so the intended behavior is locked.
4. **Readability nit:** `busy={!promptEnabled}` couples command-list busyness to a prompt-named derived value.
   - Also, `PromptInput disabled=` (line 212) still repeats the same expression instead of `!promptEnabled`.
   - Optional: rename to `busy` once and use it in both places. Not required.

## Checked, no issue
- **Keymap:**
  - Digits run in ready or finished only; streaming, applying, capturing and none give null.
  - Ctrl/Shift/AltGr (ctrlKey) are excluded.
  - `isComposing`/meta guard comes before the digit branch, so IME is safe.
  - Plain digits in the prompt never run a command.
  - Numpad codes are not `Digit*`.
- **Enter flow:** unchanged. A focused chip in `done` keeps native Enter/Space (button activation), which is the expected result.
- **Stale state:** a command run from `done` uses the same path as Regenerate/follow-up:
  - `call()` clears `notice`.
  - `refresh()` resets `answer` when `view.run !== this.run`.
  - `startRun` resets `thinking`.
  - `endedRun` drops late pieces.

  No new race class.
- **No selection** (typed prompt): chips disabled with the hint, and `runCommand` guards on selection.
- **Locked view:** the list is still gated on `!view.locked`.
- **Double-activation** (double click or two Alt+N before the refresh): the second call gets a `busy` notice. This already happens in `ready` and is not a regression.

## Plan follow-up
All touchpoints and acceptance items appear done. The plan `status: in-progress` can be closed by the lead after the item 1 manual check.

## Unresolved questions
- Is a permanent disabled chip row plus the "select text" hint above typed-prompt answers (no selection) wanted? The plan says yes. It costs answer height for the whole session.
- Should a command run clear the typed prompt text (item 2)? This is a product call.

Status: DONE
Summary: Change is correct and minimal. The Rust contract and paste/default-action safety were verified, with no contract changes. Only low-severity items remain: focus after a mouse click on a chip relies on WebView2 focus fixup and needs a manual check, plus stale typed text and test-comment nits.
