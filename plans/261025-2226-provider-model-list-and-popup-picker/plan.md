---
title: Model list per provider + model picker in the popup
status: in-review
created: 2026-10-25
---

# Model list per provider + popup model picker

Each provider holds a list of models (one of them its default); the popup header gets a
model dropdown whose pick is used for every request of that popup.

## Decisions (user, 2026-10-25)
- Pick lasts for **this popup only** (commands, prompts, Regenerate, follow-ups); every new
  popup starts on **Auto**. Nothing saved.
- **Auto** = today's rules (command's own model, else default provider's default model). A
  picked model overrides everything, commands included.
- Command editor: model chosen **from the provider's list** (+ "provider's default").
- Popup picker: **native `<select>`** styled like the current model badge, grouped by
  provider.

## Phases
| # | Phase | Status |
|---|---|---|
| 1 | [Core: model list, resolution, upgrade](phase-01-core-model-list.md) | done |
| 2 | [Shell: provider IPC, per-request pick](phase-02-shell-ipc.md) | done |
| 3 | [UI: provider form, command editor, popup picker](phase-03-ui.md) | done |

Order 1 → 2 → 3 (each builds on the previous contract). Docs + verification close phase 3.

## Contracts
- `settings.json`: `ProviderConfig` keeps `model` (= default model, so older builds still
  load the file) and gains `models: Vec<String>` (`serde(default)`). No schema bump.
- IPC (additive): `ProviderInput`/`ProviderView` + `models`; `ProviderStatus` + `choices`
  and `defaultProviderId`; `run_command`/`send_prompt`/`follow_up`/`regenerate` take an
  optional `model` (`{providerId, model}`). No new command, no ACL change.
- Command choices: a command's model must be in its provider's list ("unknownModel").

## Acceptance
- Settings: add, remove, reorder-free list of models per provider; pick the default; Test
  connection suggestions still fill the add field. Existing providers show their one model.
- Old `settings.json` (single `model`, free-text command models) loads unchanged: each
  provider's list = its model + any model its commands named; requests use the same models
  as before.
- Removing a model resets the commands that used it to the provider's default.
- Command editor offers only the provider's models; saving a model not in the list refused.
- Popup: dropdown shows Auto + every provider's models; disabled while streaming/applying;
  Enter/arrows on it act natively (never send/apply); picking model X then a command, a
  typed prompt, Regenerate and a follow-up all go to X; next popup is back on Auto.
- A pick whose provider/model vanished (settings changed while open) is refused with a
  notice, and the dropdown reloads on settings change.
- Import/export carries the lists; imported command models stay valid.
- Gates: cargo fmt/clippy/test, svelte-check, vitest, release build; real-app check against
  the dev instance with two models.

## Result
Gates green: cargo fmt/clippy/test, svelte-check 0/0, vitest 35/35, release build.
Real app (dev build, DeepSeek): existing settings loaded with `models=[deepseek-flash]`;
form added `deepseek-v4-pro` (file: model=flash, models=flash,v4-pro; list "+1 more");
popup picker "Auto (deepseek-flash)" + DeepSeek group; Enter on picker with typed text sent
nothing, Esc closed the list only; picked v4-pro → Ask, Regenerate, follow-up all logged
`model=deepseek-v4-pro`; picker disabled while streaming; next popup on Auto → flash.
Command editor: Translate model select lists default + both; Translate=v4-pro → Auto ran
v4-pro, picking flash ran flash; reset to default provider afterwards.
Review (`../reports/code-review-261025-2226-provider-model-list-and-popup-picker-report.md`):
no Critical/High. Fixed: focus back to the prompt after a mouse pick (real app: typed text
went to the prompt, model kept); two-way select binding; old free-text command models
trimmed/checked when listed (else default); doc/comment nits. Re-ran gates + popup test.
Deviation: a vanished pick fails the run in the answer area (`modelUnavailable`) instead of
a refusal notice; the picker reloads on `settings:changed`, so this needs a race.

## Out of scope
Model per history entry, a keyboard shortcut for the picker, remembering the pick across
popups, fetching the model list automatically.
