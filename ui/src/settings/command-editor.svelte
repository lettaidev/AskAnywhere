<script lang="ts">
  import { untrack } from "svelte";
  import CommandIcon from "../lib/command-icon.svelte";
  import { language, t } from "../lib/i18n";
  import {
    type CommandAction,
    type CommandSettingsView,
    commandSave,
    type ProviderView,
    refusalText,
  } from "../lib/settings-client";
  import CommandHotkeyField from "./command-hotkey-field.svelte";

  // Command editor: built-in or custom. For a built-in, an empty field (or the shipped text)
  // means "as shipped", so later fixes to the built-in still arrive.

  let {
    initial,
    providers,
    readOnly,
    onsaved,
    oncancel,
  }: {
    /** The command being edited, or null for a new one. */
    initial: CommandSettingsView | null;
    providers: ProviderView[];
    readOnly: boolean;
    onsaved: () => void;
    oncancel: () => void;
  } = $props();

  const ACTIONS: { value: CommandAction; label: "command.actionReplace" | "command.actionInsertBelow" | "command.actionCopy" | "command.actionView" }[] = [
    { value: "replace", label: "command.actionReplace" },
    { value: "insertBelow", label: "command.actionInsertBelow" },
    { value: "copy", label: "command.actionCopy" },
    { value: "view", label: "command.actionView" },
  ];

  // Initial values only: the form is edited locally, then saved.
  const start = untrack(() => initial);
  const builtinName = start?.builtin ? (language === "vi" ? start.nameVi : start.nameEn) : "";
  let name = $state(start?.name ?? builtinName);
  let emoji = $state(start?.emoji ?? "");
  let instruction = $state(start?.instruction ?? "");
  let action = $state<CommandAction>(start?.defaultAction ?? "replace");
  let answerLanguage = $state(start?.answerLanguage ?? "");
  let hotkey = $state(start?.hotkey ?? "");
  /** "" = the default provider. */
  let providerId = $state(start?.providerId ?? "");
  let model = $state(start?.model ?? "");
  let enabled = $state(start?.enabled ?? true);
  let error = $state("");
  let busy = $state(false);

  const chosen = $derived(providers.find((p) => p.id === providerId));

  async function save(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = "";
    try {
      await commandSave({
        id: start?.id ?? null,
        enabled,
        name,
        emoji,
        instruction,
        defaultAction: action,
        answerLanguage,
        hotkey,
        providerId: providerId || null,
        model: providerId ? model : "",
      });
      onsaved();
    } catch (e) {
      error = refusalText(e);
    } finally {
      busy = false;
    }
  }
</script>

<form class="tab-page" onsubmit={save}>
  <h2>{t(start ? "command.editTitle" : "command.addTitle")}</h2>
  <div class="name-row">
    <!-- What the popup will show: the emoji, else the built-in's own icon. -->
    <span class="preview"><CommandIcon emoji={emoji.trim()} icon={start?.icon ?? ""} size={18} /></span>
    <label class="field emoji">
      {t("command.emoji")}
      <input bind:value={emoji} maxlength="8" autocomplete="off" aria-describedby={start?.builtin ? "emoji-hint" : undefined} />
    </label>
    <label class="field name">
      {t("command.name")}
      <input bind:value={name} required={!start?.builtin} maxlength="60" autocomplete="off" placeholder={builtinName} />
    </label>
  </div>
  {#if start?.builtin}<p class="hint" id="emoji-hint">{t("command.emojiBuiltinHint")}</p>{/if}
  <label class="field">
    {t("command.instruction")}
    <textarea bind:value={instruction} rows="5" maxlength="4000" required={!start?.builtin}></textarea>
  </label>
  <p class="hint">{t("command.instructionHint")}</p>
  <label class="field">
    {t("command.action")}
    <select bind:value={action}>
      {#each ACTIONS as item (item.value)}
        <option value={item.value}>{t(item.label)}</option>
      {/each}
    </select>
  </label>
  <label class="field">
    {t("command.language")}
    <input
      bind:value={answerLanguage}
      maxlength="40"
      autocomplete="off"
      placeholder={t(start?.id === "translate" ? "command.languageAutoTranslate" : "command.languageAuto")}
    />
  </label>
  <CommandHotkeyField bind:value={hotkey} />
  <label class="field">
    {t("command.provider")}
    <!-- Another provider has other models: back to its default. -->
    <select bind:value={providerId} onchange={() => (model = "")}>
      <option value="">{t("command.providerDefault")}</option>
      {#each providers as provider (provider.id)}
        <option value={provider.id}>{provider.name}</option>
      {/each}
    </select>
  </label>
  {#if chosen}
    <label class="field">
      {t("command.model")}
      <select bind:value={model}>
        <option value="">{t("command.modelProviderDefault", { model: chosen.model })}</option>
        {#each chosen.models as name (name)}
          <option value={name}>{name}</option>
        {/each}
        {#if model && !chosen.models.includes(model)}
          <!-- Saved before the provider's list changed: kept until another one is picked. -->
          <option value={model}>{model}</option>
        {/if}
      </select>
    </label>
  {/if}
  <label class="inline">
    <input type="checkbox" bind:checked={enabled} />
    {t("command.enabled")}
  </label>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  <div class="buttons">
    <button type="submit" class="primary" disabled={busy || readOnly}>{t("form.save")}</button>
    <button type="button" onclick={oncancel}>{t("form.cancel")}</button>
  </div>
</form>

<style>
  .name-row {
    display: flex;
    gap: 8px;
  }

  .preview {
    display: flex;
    align-items: center;
    justify-content: center;
    align-self: flex-end;
    width: 32px;
    height: 32px;
    color: var(--accent-text);
  }

  .emoji {
    width: 72px;
  }

  .name {
    flex: 1;
  }
</style>
