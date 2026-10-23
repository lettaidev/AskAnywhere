<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import {
    type AppRuleView,
    type AppRulesView,
    appRulesList,
    type CommandSettingsView,
    commandsList,
    refusalText,
  } from "../lib/settings-client";
  import AppRuleEditor from "./app-rule-editor.svelte";
  import RunningAppPicker from "./running-app-picker.svelte";

  // Apps tab: built-in rules and the user's own, one row per app. Editing an app saves only
  // what differs from its built-in rule; adding one starts from the running-app picker.

  let view = $state<AppRulesView | null>(null);
  let commands = $state<CommandSettingsView[]>([]);
  let editing = $state<AppRuleView | "pick" | null>(null);
  let error = $state("");

  async function load() {
    const [rules, list] = await Promise.all([appRulesList(), commandsList()]);
    view = rules;
    commands = list.commands;
  }

  function reload() {
    editing = null;
    load().catch((e: unknown) => (error = refusalText(e)));
  }

  /** An app from the picker: its existing row, or a new rule with the unknown-app defaults. */
  function picked(exe: string, appName: string | null) {
    const existing = view?.apps.find((app) => app.exe.toLowerCase() === exe.toLowerCase());
    editing = existing ?? {
      exe,
      appName,
      builtin: false,
      customized: false,
      riskClass: "other",
      newlineKey: "shiftEnter",
      captureStrategy: "auto",
      pasteFormat: "plain",
      blocked: false,
      pinnedCommands: [],
    };
  }

  onMount(reload);
</script>

{#if editing === "pick"}
  <RunningAppPicker onpick={picked} oncancel={() => (editing = null)} />
{:else if editing}
  <AppRuleEditor
    initial={editing}
    {commands}
    readOnly={!!view?.readOnly}
    onsaved={reload}
    oncancel={() => (editing = null)}
  />
{:else}
  <p class="hint">{t("perApp.hint")}</p>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  {#if view}
    <ul class="rows">
      {#each view.apps as app (app.exe)}
        <li>
          <span class="name">
            {app.appName ?? app.exe}
            {#if app.appName}<span class="exe">{app.exe}</span>{/if}
          </span>
          <span class="badges">
            {#if app.blocked}<span class="badge warn">{t("perApp.blockedBadge")}</span>{/if}
            {#if app.customized}
              <span class="badge">{t("perApp.customized")}</span>
            {:else if app.builtin}
              <span class="badge">{t("perApp.builtin")}</span>
            {/if}
          </span>
          <button type="button" onclick={() => (editing = app)}>{t("perApp.edit")}</button>
        </li>
      {/each}
    </ul>
    <div class="buttons">
      <button type="button" disabled={view.readOnly} onclick={() => (editing = "pick")}>
        {t("perApp.add")}
      </button>
    </div>
  {/if}
{/if}

<style>
  .rows {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 6px 8px;
    border-radius: 6px;
  }

  li:hover {
    background: var(--surface);
  }

  .name {
    flex: 1;
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  .exe {
    margin-left: 6px;
    font-size: 11px;
    opacity: 0.6;
  }

  .badges {
    display: flex;
    gap: 4px;
  }

  .badge {
    padding: 0 6px;
    font-size: 11px;
    border: 1px solid var(--border);
    border-radius: 8px;
    opacity: 0.8;
  }

  .badge.warn {
    color: var(--warn);
    border-color: var(--warn);
  }
</style>
