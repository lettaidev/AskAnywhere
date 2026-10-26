# Phase 3 — UI: provider form, command editor, popup picker

## Files
- `ui/src/lib/settings-client.ts`, `ui/src/lib/ipc.ts` (types, optional `model` arg)
- `ui/src/lib/provider-form.svelte` (model list editor; also used by first-run guide)
- `ui/src/settings/providers-section.svelte` (summary: default model + "+N")
- `ui/src/settings/command-editor.svelte` (model `<select>`)
- `ui/src/popup/popup-app.svelte`, `ui/src/popup/popup-session.svelte.ts`,
  new `ui/src/popup/model-picker.svelte`
- `ui/src/lib/i18n/en.json`, `vi.json`
- Docs: `docs/system-architecture.md`, README settings line

## Steps
1. Provider form: list of models, each row = radio "default" + name + remove; add field
   (datalist from Test connection; Enter or "Add" adds). Presets fill one model. Saving sends `model` (default) + `models`.
2. Command editor: provider select unchanged; model `<select>`: "Provider's default
   (name)" + the provider's models; a saved model not in the list shown as an extra
   option (only possible before upgrade ran; harmless).
3. Popup: `ModelPicker` replaces the `.model` badge in the header: `<select>` with
   "Auto (default-model)" + `<optgroup>` per provider. Hidden when < 2 choices (shows the
   plain badge as today). Disabled while streaming/applying. Session holds `pick`, reset
   in `reset()` (popup hide / capture); every run call passes it.
4. Reload `providerStatus` on `settings-changed`; drop a pick that is no longer listed.
5. Keymap context: focus on a `<select>` counts as `onButton` (Enter acts natively), and
   the prompt-refocus effect leaves a focused select alone.
6. i18n: picker labels, "Add model", "Default", "tooManyModels", "unknownModel",
   "modelUnavailable".
7. Docs: architecture (resolution order: popup pick → command choice → default) + README.

## Validation
svelte-check, vitest (keymap select case, choice helper), real app (dev instance, HMR):
two models on DeepSeek → pick 2nd, run command/prompt/regenerate/follow-up → log shows the
picked model; new popup back on Auto; Settings list add/remove/default; command editor
select; old settings file loads. Code review subagent before reporting.

## Risks
Native select dropdown in WebView2 under a frameless window — check it opens and is not
clipped (it is a separate OS popup, so it should not be). Esc while the list is open closes
the list, not the popup.
