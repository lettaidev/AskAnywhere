<script lang="ts">
  import { untrack } from "svelte";
  import CommandIcon from "../lib/command-icon.svelte";
  import { language, t } from "../lib/i18n";
  import {
    type AppRuleView,
    appRuleReset,
    appRuleSave,
    type CaptureStrategy,
    type CommandSettingsView,
    type NewlineKey,
    type PasteFormat,
    refusalText,
    type RiskClass,
  } from "../lib/settings-client";

  // One app's rule. Rust stores only what differs from the built-in rule, so later fixes
  // to the preset still arrive for the rest.

  let {
    initial,
    commands,
    readOnly,
    onsaved,
    oncancel,
  }: {
    initial: AppRuleView;
    /** All commands, for pinning (only those that are on are offered). */
    commands: CommandSettingsView[];
    readOnly: boolean;
    onsaved: () => void;
    oncancel: () => void;
  } = $props();

  const MAX_PINNED = 9;

  // Initial values only: the form is edited locally, then saved.
  const start = untrack(() => initial);
  let riskClass = $state<RiskClass>(start.riskClass);
  let newlineKey = $state<NewlineKey>(start.newlineKey);
  let captureStrategy = $state<CaptureStrategy>(start.captureStrategy);
  let pasteFormat = $state<PasteFormat>(start.pasteFormat);
  let blocked = $state(start.blocked);
  /** In pin order: a new pin goes last. Pins of commands that no longer exist (deleted, or a
   *  built-in an update removed) are dropped: they are not shown and would refuse the save. */
  let pinned = $state<string[]>(
    start.pinnedCommands.filter((id) => untrack(() => commands).some((c) => c.id === id)),
  );
  let error = $state("");
  let busy = $state(false);

  const offered = $derived(commands.filter((c) => c.enabled || pinned.includes(c.id)));
  const commandName = (c: CommandSettingsView) =>
    c.name ?? (language === "vi" ? c.nameVi : c.nameEn);

  function togglePin(id: string, on: boolean) {
    pinned = on ? [...pinned.filter((p) => p !== id), id] : pinned.filter((p) => p !== id);
  }

  async function run(action: () => Promise<void>) {
    busy = true;
    error = "";
    try {
      await action();
      onsaved();
    } catch (e) {
      error = refusalText(e);
    } finally {
      busy = false;
    }
  }

  function save(event: SubmitEvent) {
    event.preventDefault();
    void run(() =>
      appRuleSave({
        exe: start.exe,
        riskClass,
        newlineKey,
        captureStrategy,
        pasteFormat,
        blocked,
        pinnedCommands: pinned,
      }),
    );
  }
</script>

<form class="tab-page" onsubmit={save}>
  <h2>{t("perApp.editTitle", { app: start.appName ?? start.exe })}</h2>
  {#if start.appName}<p class="hint">{start.exe}</p>{/if}
  <label class="inline">
    <input type="checkbox" bind:checked={blocked} />
    {t("perApp.blocked")}
  </label>
  <fieldset class="group" disabled={blocked}>
    <label class="field">
      {t("perApp.risk")}
      <select bind:value={riskClass}>
        <option value="other">{t("perApp.riskOther")}</option>
        <option value="chat">{t("perApp.riskChat")}</option>
        <option value="terminal">{t("perApp.riskTerminal")}</option>
      </select>
    </label>
    <label class="field">
      {t("perApp.newline")}
      <select bind:value={newlineKey}>
        <option value="enter">Enter</option>
        <option value="shiftEnter">Shift+Enter</option>
        <option value="altEnter">Alt+Enter</option>
      </select>
    </label>
    <label class="field">
      {t("perApp.capture")}
      <select bind:value={captureStrategy}>
        <option value="auto">{t("perApp.captureAuto")}</option>
        <option value="uiaOnly">{t("perApp.captureUiaOnly")}</option>
        <option value="clipboardOnly">{t("perApp.captureClipboardOnly")}</option>
        <option value="clipboardCtrlShiftC">{t("perApp.captureCtrlShiftC")}</option>
      </select>
    </label>
    <label class="field">
      {t("perApp.paste")}
      <select bind:value={pasteFormat}>
        <option value="plain">{t("perApp.pastePlain")}</option>
        <option value="rich">{t("perApp.pasteRich")}</option>
      </select>
    </label>
    <p class="hint">{t("perApp.pasteHint")}</p>
    <div class="field">
      <span>{t("perApp.pinned")}</span>
      <ul class="pins">
        {#each offered as command (command.id)}
          {@const on = pinned.includes(command.id)}
          <li>
            <label class="inline">
              <input
                type="checkbox"
                checked={on}
                disabled={!on && pinned.length >= MAX_PINNED}
                onchange={(e) => togglePin(command.id, e.currentTarget.checked)}
              />
              <CommandIcon emoji={command.emoji} icon={command.icon} size={13} />
              {commandName(command)}
            </label>
          </li>
        {/each}
      </ul>
    </div>
  </fieldset>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  <div class="buttons">
    <button type="submit" class="primary" disabled={busy || readOnly}>{t("form.save")}</button>
    {#if start.customized}
      <button
        type="button"
        disabled={busy || readOnly}
        onclick={() => run(() => appRuleReset(start.exe))}
      >
        {t(start.builtin ? "perApp.reset" : "perApp.remove")}
      </button>
    {/if}
    <button type="button" onclick={oncancel}>{t("form.cancel")}</button>
  </div>
</form>

<style>
  fieldset {
    margin: 0;
    padding: 0;
    border: none;
    gap: 14px;
  }

  fieldset:disabled {
    opacity: 0.5;
  }

  .pins {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 2px 8px;
    margin: 4px 0 0;
    padding: 0;
    list-style: none;
  }
</style>
