# Code review: UI (popup capture button, saved model pick)

Date 2026-10-26. Scope: uncommitted `ui/` diff (ipc.ts, popup-session.svelte.ts, popup-app.svelte, icon.svelte, en/vi.json, popup-session.test.ts) plus the Rust callees it relies on (session_commands.rs, screen_capture_flow.rs, provider_setup.rs, settings_admin.rs, capture_flow.rs, popup_window.rs, paste_retry.rs).
Excluded: plans/261021-1640-.../plan.md, .claude/.env.example, context.html.
Gates: **not re-run**. The Bash tool failed in this session (a wrapper parse error on every command, even `echo`). Your `pnpm check` (0/0) and `pnpm test` (47 passed) are taken as given. I also could not read `git diff`, so the review is based on the current files.

## Verdict
The UI work matches the phase-2 steps. One **High** gap breaks the user decision "acts exactly like a pick": the command-hotkey auto-run in Rust ignores the saved pick. Everything else is Low or informational.

## (a) Phase-2 steps and acceptance

| Item | Status | Evidence |
|---|---|---|
| `reset()` → `pick = provider?.savedPick ?? null` | met | popup-session.svelte.ts:81 |
| `popup-shown` → `loadProvider(true)` sets pick from `savedPick` | met | popup-app.svelte:167, popup-session.svelte.ts:104-111 |
| Settings change: a pick that is gone → `savedPick`, else kept | met | popup-session.svelte.ts:107-109 |
| `choosePick`: sets pick, updates cached `savedPick`, calls `modelPickSave`, logs failures | met; read-only skips the save (closes the info note in the core review) | :118-124 |
| `captureScreenArea()` guard: view / locked / streaming / applying | met | :127-130 |
| Errors logged | **deviation (better)**: uses `call()`, so refusals become `refused.*` notices instead of only being logged | :129 |
| Header button: `scan`, 16 px, `icon-button`, title + aria-label, before the picker, shown when `view && !locked && !showSetup`, `disabled={!promptEnabled}` | met | popup-app.svelte:226-238 |
| Picker binding via getter/setter | met (Svelte 5.57 supports function bindings) | :244 |
| i18n en "Capture screen area" / vi "Chụp vùng màn hình" | met; same as `tray.captureScreen` | en/vi.json:397 |
| lucide `scan` paths | match lucide | icon.svelte:92 |
| Tests listed in the phase | present | popup-session.test.ts:126-224 (quality: see L4) |
| Acceptance "new popup … uses it for **commands**" | **not met for command hotkeys** | H1 |

## (b) Regression walk

- **model-picker.svelte**: unchanged. The function binding's setter runs `choosePick`. After that, `onchange` → `onpicked` → focus goes back to the prompt for a mouse pick; arrow keys keep focus on the select. `disabled` still follows `promptEnabled`. OK.
- **settings:changed**: `loadSettings` still calls `loadProvider()` (restore=false) only once a provider has been loaded (popup-app.svelte:141). A pick that is still listed is kept; a removed one goes to Rust's `savedPick`, which Rust already dropped, so it becomes null → Auto with no error. OK.
- **popup-hidden**: `reset()` now also restores the cached saved pick, and `notice`, `view` and `showSetup` are still cleared. OK.
- **popup-shown order**: the pick from `reset()` (on `popup-capturing`) is already the cached saved pick for any warm popup, so the first request uses it. The only exception is the **first popup after app start**, where the cache is empty (L1).
- **Keymap**: `onButton` matches `button` (popup-app.svelte:59), so Enter or Space on the new button activates the button natively and never sends or applies. OK.
- **Drag region**: the new control is a `<button>` like the existing ×, which already lives in the same `data-tauri-drag-region="deep"` header. Same behaviour, but this still needs the manual check in phase 3.
- **CSS**: `.icon-button:disabled` (popup-app.svelte:467) has the same specificity as `.icon-button:hover` and comes after it, so the disabled button does not light up. `.close:hover` is unaffected because × is never disabled. OK.
- **Setup screen**: the button is hidden when `showSetup` is true. On an unconfigured app, `showSetup` is only set after `loadProvider(true)` resolves, so the button (like the prompt before this change) can appear for one frame. Pre-existing pattern; cosmetic.
- **show_again (failed paste)**: this creates a fresh session, so `popup-capturing` → `reset()` runs. A read-only pick is lost there, which matches the "this popup only" rule.

## (c) Contract use

- **camelCase**: `ModelPick` is `rename_all = "camelCase"` (provider_config.rs:61). settings.json uses the separate `stored_pick` adapter, so IPC `savedPick` is `{providerId, model}`. The `{ model }` arg with `null` maps to `Option<ModelPick>::None`. `{ sessionId }` maps to `session_id`. OK.
- **Refusal codes from `capture_screen_area`**: `busy` → `refused.busy` (exists). `sessionClosed` → `refused.sessionClosed` (exists; "This popup is out of date…"). **`refused.sessionLocked` does not exist** in en or vi, so `messageKey` falls back to `refused.other` ("That didn't work. Try again."). This is acceptable. It is only reachable with a stale unlocked view, because the button is hidden while locked. A dedicated string is optional.
- **On success**: `call()` fires a `refresh()` after the popup is gone. The response carries the new Selecting session id (or none), which differs from `expected`, so it is dropped. Harmless; it costs one extra IPC call.

## Findings

### High

**H1. The command-hotkey auto-run ignores the saved pick.** src-tauri/src/capture_flow.rs:198-213
`run_command` calls `answer_stream::start(app, seq, RunKind::Command(command), None)`. The doc comment there still says "A fresh popup has no model picked". This is the only `answer_stream::start` call that does not take a pick; the four IPC callers pass the popup's pick.

Failure scenario:
1. The user picks "pro" in the popup (saved).
2. They close it and press the "Explain" command hotkey.
3. The popup header shows **pro** in the picker. The picker is disabled while streaming, so the user cannot see or fix the mismatch.
4. The answer comes from Explain's own model, or the default.
5. Ctrl+R (Regenerate) then answers with pro.

So two answers in the same popup come from different models with no visible cause, which contradicts "acts exactly like a pick". Phase 1 missed this, and so did the core review.

Fix (Rust, small):
```rust
/// A command hotkey's command starts streaming at once; Enter is still needed to apply it.
/// It uses the popup's saved model like any request of the popup (none saved: the
/// command's own or the default model).
fn run_command<R: Runtime>(app: &AppHandle<R>, seq: u64, id: &str) {
    ...
    let pick = settings.saved_pick().cloned();
    if let Err(code) = answer_stream::start(app, seq, RunKind::Command(command), pick.as_ref()) {
```
Add a test if `capture_flow` has a seam for it; otherwise do a manual check in phase 3.

### Low

**L1. The very first popup after start begins on Auto until `provider_status` returns.** popup-app.svelte:140-143, 163-169
At mount `session.provider` is null, so `loadSettings` skips `loadProvider`. On the first popup, `reset()` sets `pick = null`, and the saved pick only arrives after the `popup-shown` round trip (a few ms). An Alt+N pressed inside that window runs on Auto.

The window is tiny for manual input. It is also why the picker "pops in" on the first popup (pre-existing).

Fix: warm the cache once at mount, for example call `session.loadProvider(true)` unconditionally in `onMount` (the page loads hidden at startup), and keep the `session.provider` guard only inside `loadSettings` for the settings:changed path.

**L2. Concurrent `loadProvider` calls are not ordered.** popup-session.svelte.ts:104-111
`popup-shown` (restore=true) and `settings:changed` (restore=false) can overlap. If the older response resolves last, it overwrites `provider` with a stale snapshot. It can also set `pick` to a saved pick that Settings just removed, and the next request then fails with `modelUnavailable`.

The same race exists for a mouse pick made before the restore response arrives: Rust's snapshot predates the save, so the pick in this popup reverts. In read-only mode the reversion is permanent.

Rare, and largely pre-existing. Fix: a request counter like `refresh()`'s `refreshes` (drop any response that is not the latest).

**L3. Each arrow-key step on the select writes settings.json.** popup-session.svelte.ts:118-124
Arrow keys on the closed select fire `change` for every step, so browsing 8 models means 8 `model_pick_save` calls. Each is a synchronous command, so the file write runs on the main thread. Rust skips a save only when the value is unchanged.

Ordering between invokes is not guaranteed. A late earlier save could land after the final one, and then the saved model differs from the one shown. Low impact.

Option: save only the latest pick (a trailing debounce of about 300 ms, flushed on `popup-hidden`), or accept.

**L4. The tests do not prove the main behaviours.** popup-session.test.ts
- The `runCommand` mock drops the third argument (lines 5 and 11). No test proves that a restored pick is actually **sent** with a request, which is the core of the user decision. Forward `model` and assert `runCommand` is called with `(5, "explain", pro)` after `loadProvider(true)` + `reset()` + `capturing()`.
- "a failed save keeps the pick" (lines 180-190) passes even with no `.catch`, because `pick` is set synchronously. Await the rejection (for example `await vi.waitFor(() => expect(logged).toHaveBeenCalled())`) so the logging path is proven.
- The capture-button test does not cover the `applying` state or a refused call. Add a case where `mockRejectedValue("busy")` sets `notice` to the `refused.busy` text.

**L5. A stale comment.** model-picker.svelte:7-8
"for every request of this popup" now also applies to the next popups. Reword, for example: "… one model of one provider, for every request (remembered for the next popups)."

### Informational
- **Settings hint.** A persistent popup pick now overrides commands' own models (`command.model` in Settings) until Auto is picked. That is the user's decision, but the command editor does not mention it. Consider a phrase in the command-model hint during phase 3; `form.modelsHint` already says "…unless a command or the popup picks another one".
- **Vietnamese wording.** `popup.modelPickerHint` is fine. A smoother phrasing would be "Model dùng cho các yêu cầu, được ghi nhớ cho các lần mở sau. …". `popup.model` = "Mô hình đang dùng" is the only "Mô hình" in vi.json (everything else says "model"). That inconsistency predates this change, but both strings sit on the same picker.
- **English.** "remembered for the next popups" could be "remembered for next time". Nit.
- **Unhandled rejection.** The `popup-shown` handler's `loadProvider(true).then(...)` has no `.catch` (popup-app.svelte:167). It was pre-existing, but now that it carries the restore it is worth adding `console.error("provider_status failed", e)` to match `loadSettings`.
- **Comment density and patterns.** Consistent with the surrounding code. No plan IDs in comments. i18n keys are added to both files at the same position (the parity test covers this).

## Recommended actions
1. H1: pass `settings.saved_pick()` in `capture_flow::run_command` and fix its comment.
2. L4: strengthen the three tests (pick forwarded, rejection awaited, refused notice).
3. L1: warm the provider cache at mount.
4. L2/L3: request counter; debounce or accept.
5. L5 and the informational wording items.
6. Phase 3 manual checks: drag from the new button does not move the window; command hotkey with a saved pick (after H1); first popup after restart shows and uses the saved model.

## Unresolved questions
1. H1: should a command hotkey use the saved popup pick (consistent with "exactly like a pick"), or keep the command's own model? The header would then need to show Auto for that popup, which contradicts "restored in every new popup". Recommend the saved pick.
2. L3: accept one settings write per arrow step, or debounce?
3. Add a dedicated `refused.sessionLocked` string, or keep the `refused.other` fallback?

Status: DONE_WITH_CONCERNS
Summary: The UI meets the phase-2 steps with no regressions in the picker, keymap, CSS, reset or settings reload paths. One High gap: the command-hotkey auto-run (capture_flow.rs:209) ignores the saved pick while the header shows it.
Concerns/Blockers: Bash was broken in this session, so I could not re-run `pnpm check`/`pnpm test` or read `git diff`; I relied on your green gate run.
