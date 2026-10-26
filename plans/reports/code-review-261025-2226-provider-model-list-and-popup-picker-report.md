# Code review: provider model list + popup model picker

Date: 2026-10-25. Static review only. The Bash tool fails here (`ENAMETOOLONG uv_spawn`), so there was no `git diff`. I could not compare against HEAD, so every "no regression" claim comes from reading the current files plus grepping all callers. Gates were not rerun; the ones reported green were taken as given.

## Scope
Core: provider_config.rs, settings_schema.rs, settings_import_export.rs, command_catalog.rs, settings_store.rs (load → upgrade).
Shell: provider_admin.rs (+tests), provider_setup.rs, answer_stream.rs, capture_flow.rs:188, ipc/session_commands.rs.
UI: ipc.ts, settings-client.ts, provider-form.svelte (+ onboarding/provider-step.svelte), model-choices.ts (+test), model-picker.svelte, popup-app.svelte, popup-session.svelte.ts, command-editor.svelte, providers-section.svelte, i18n en/vi, error-text.ts, popup-keymap.ts.
Docs: system-architecture.md, README.md.

## Overall
Clean, small, and follows the house patterns. The resolution order matches the user's decisions. Error codes reach a translated string on every surface. No Critical or High findings. One Medium finding about popup focus and keyboard behavior. The rest are Low.

## Critical
None.

## High
None.

## Medium

**M1. After a pick, focus stays on the `<select>`, so typed text goes to the select's type-ahead (plausible; code path verified).**
- Where: popup-app.svelte:100-104 (the refocus effect deliberately skips a focused `select`) and model-picker.svelte:31 (`onchange` only sets `pick`).
- Scenario: the user clicks the picker, chooses "reasoner", then starts typing "summarize…". The keys go to the focused, closed select. Chromium on Windows type-ahead jumps to the first option starting with "s" and fires `change`, so `pick` silently becomes a different model. The prompt gets nothing, and Enter does nothing (`onButton` is true).
- The same happens after a run. The select is disabled while streaming. If WebView2 keeps focus on the disabled element, the effect still sees `select` as focused and never refocuses the prompt for a follow-up. This part is unverified.
- Fix options:
  - (a) After a pointer pick (or Enter/Space choosing from the open list), call a `onpicked` prop that focuses the prompt. Do not refocus on arrow-key changes of the closed select, or arrow browsing breaks.
  - (b) In the select's `onkeydown`: a printable key with no modifier → `preventDefault`, focus the prompt, and append the character.
- Check this in the planned real-app run.

## Low

**L1. The upgrade appends models named by commands without the `normalized` checks.**
- Where: settings_schema.rs:148-162. Models are not trimmed, and there is no 200-char or 50-model cap.
- Old builds stored free-text command models with no length limit (I found no model length check in command_catalog).
- Scenario (rare): an old file has a command model over 200 chars. After upgrade, every save of that provider fails with `modelTooLong`, and the message does not say which model is too long. The user has to find it and remove it.
- Same on import: settings_import_export.rs:44 → `upgrade`, then :60 `normalized`. A list over 50 (50 commands + the default = 51 is possible, since MAX_COMMANDS = 50) skips the whole imported provider, so its commands lose their choice.
- An untrimmed `" big "` gets trimmed by `normalized`. `import_commands` then checks `has_model(" big ")`, which fails, so that command silently falls back to the default (command_catalog.rs:393).
- Fix: in `fill_model_lists`, trim each model and skip empty or over-limit names, or cap at MAX_MODELS. Trim in the `import_commands` check too.

**L2. A stale pick starts a run, then fails (verified).**
- Where: answer_stream.rs:40 then :43. `start_run` runs before `resolve_with_pick`.
- With a vanished pick, Regenerate or a follow-up replaces the answer on screen with `error.modelUnavailable`. The acceptance text says "refused with a notice".
- The window is small: `loadProvider` drops the pick on `settings-changed` (popup-session.svelte.ts:99-106). The same behavior already exists for `noProvider` and `keyUnavailable`.
- Option: resolve before `start_run` and return `Err("modelUnavailable")`, with a `refused.modelUnavailable` i18n key. Or accept as is and note it.

**L3. A pick dropped on settings reload goes back to Auto with no notice** (popup-session.svelte.ts:102-104). The select visibly shows Auto, so this is acceptable, but it differs from the acceptance wording. Flagging for the lead only.

**L4. ProviderStatus differs from the plan contract.**
- Plan: plan.md "Contracts" and phase-02 step 2.
- No `defaultProviderId` field (unused by the UI, so harmless).
- The default model is not necessarily first in each provider's group: provider_setup.rs:52 uses list order, and `fill_models` inserts the default at the front only when it is missing.
- Fix: update the plan text, or sort the default first.

**L5. The keymap `select` case has no test.**
- Phase-03 validation names "vitest (keymap select case)".
- `onButton` is computed in popup-app.svelte:56 (`closest("button, a, select")`), and popup-keymap.ts and its test are unchanged.
- The behavior is covered by the existing `onButton` tests, but the select mapping itself is untested. Also update the `KeyContext.onButton` doc (popup-keymap.ts:38 says "button or link").

**L6. Comment accuracy (unverified on Windows).** popup-app.svelte:55 says Enter "opens its list". On Windows Chromium, Space, Alt+Down or F4 open a closed select; Enter most likely does nothing. The behavior (never send or apply) is correct either way. Reword to "Enter belongs to the picker (never sends)".

**L7. Test connection adds the typed name to the list as a side effect.** provider-form.svelte:98 (`input()` → `addModel()`) runs for Test too. A mistyped name gets "not among the listed models" and stays in the list until the user removes it. Option: only add on Save, and pass `[...models, typed]` for Test.

**L8. Docs.**
- system-architecture.md:210 says "a provider without `models` gets…". The fill actually runs for every provider on every load and import.
- README.md:26 and :33 are longer than the file's ~95-char wrap.
- The VI line 50 has no Quit sentence while the EN one does. Could not tell whether that predates this change.

**L9. Minor.**
- popup-session.svelte.ts:169-170 has a double blank line (leftover).
- `ModelPick` derives `Serialize` but is never serialized.
- Datalist id "model-list" is a static id. Fine while only one form is mounted.

**L10. Unverified: select `value` attribute vs. option re-render.** model-picker.svelte:31 uses the one-way `{value}`. If `choices` arrive after the `{#key rendered}` remount, the options re-render. If Svelte's select handling does not re-apply the value, the select could show Auto while `pick` still holds model X. I could not read the Svelte source (node_modules is blocked). Confirm in the real-app check: change settings while a pick is active and the model is still listed.

## Explicit checks
(a) Acceptance criteria:

| Criterion | Result |
|---|---|
| Settings add/remove/default | met |
| Test suggestions via datalist | met |
| Existing providers show one model | met |
| Old file loads; lists = model + command models; same models used | met (test `files_before_model_lists_keep_their_models`) |
| Removing a model resets its commands | met (`upsert_provider` + test) |
| Command editor offers list only; `unknownModel` refused | met |
| Popup Auto + models grouped; disabled while streaming/applying | met |
| Enter never sends/applies on the select | met |
| Pick passed to command/prompt/regenerate/follow-up | met |
| Reset on hide and on capture | met |
| Vanished pick | partially met: dropped on reload (L3); a race goes to the answer area, not a notice (L2) |
| Import/export carries lists | met (round-trip test asserts `models`) |
| Release build and real-app check | not verifiable here |

(b) Callers:
- `answer_stream::start`: session_commands.rs (4 calls) and capture_flow.rs:188 (`None`). All updated.
- `provider_setup::provider`: one caller.
- `upsert_provider`: provider_admin.rs:136, merge, tests.
- `save_command` / `import_commands` / `normalized` / `upgrade`: settings_store load (both branches), `parse`, `connection_test`, `config_of`.
- First-run guide (provider-step.svelte:53) uses `ProviderForm initial={null}`. Custom preset → empty list, add field `required`; Test with empty default → listing-only. Works.
- UI run wrappers require `model`, so svelte-check enforces every call site.

(c) Compatibility:
- New build reading an old file: `models` serde default + upgrade. OK.
- Older build reading a new file: `models` ignored (no `deny_unknown_fields`), `model` kept, command models resolve by free text. OK.
- Older build saving drops `models`; the re-upgrade rebuilds from `model` + command models. Documented loss.
- IPC is additive. A missing `model` argument maps to `Option` → `None`. No ACL change.

(d) Error-code translation:

| Code | Surfaces at | Translated by |
|---|---|---|
| `modelTooLong`, `tooManyModels` | upsert | `provider.error.*` |
| `modelTooLong`, `tooManyModels` | Test (status null) | `provider.error.*` branch, provider-form.svelte:136 |
| `unknownModel` | `command_save` | `settings.error.unknownModel` via `refusalText` |
| `modelUnavailable` | SessionError in answer area | `error.modelUnavailable` via `errorText` |

en and vi have the same keys. Comment density and naming match the codebase.

(e) Privacy: only a settings model id is logged (`?model` on "request started", answer_stream.rs:45-52). No prompt or selection text is logged. `ProviderStatus.choices` carries only provider id, name and model (no URL or key). The pick from the popup is checked against settings, so the popup cannot steer a request to an unlisted model or provider.

(f) Popup keyboard/focus:
- `onButton` includes `select`, so Enter never sends or applies.
- Arrows are not in the keymap, so they act natively.
- Esc with the list closed → close/stop. Same as for buttons.
- Esc with the list open → handled by the native popup (expected; not verified).
- Alt+digits still run commands.
- The header drag region does not drag from it: tauri 2.12.4 drag.js CLICKABLE_TAGS includes SELECT and LABEL; the chevron has `pointer-events: none`.
- Refocus problem: M1.

## Recommended actions
1. M1: refocus the prompt after a pointer pick, or forward printable keys to the prompt. Check it in the real app.
2. L1: harden `fill_model_lists` (trim, skip invalid, cap) and trim in the `import_commands` check.
3. L2/L3: decide refuse-before-start vs. current behavior; align the plan wording.
4. L4/L5/L8: align the plan contract and docs; add the keymap/select test or fix the doc comment.

## Unresolved questions
- Should a pick dropped by a settings change show a notice (acceptance wording) or silently go back to Auto?
- WebView2 behavior to confirm in the real-app run: does Enter open a closed select (L6), does focus stay on a select once it is disabled (M1), and does the select value stay right after option re-render (L10)?

Status: DONE_WITH_CONCERNS
Summary: The implementation meets the plan and user decisions. Contracts, compatibility, i18n and privacy check out. The one Medium is popup focus staying on the select after a pick, where typed text silently changes the model.
Concerns/Blockers: Static review only. No git diff was available, so regressions against HEAD are unverified, and the WebView2 behaviors need the real-app check.
