<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import { refusalText, type RunningApp, runningAppsList } from "../lib/settings-client";

  // Picks an app for a new rule (or the blocklist): one of the apps open now, or a typed
  // program file name for an app that is not running.

  let {
    onpick,
    oncancel,
  }: {
    onpick: (exe: string, appName: string | null) => void;
    oncancel: () => void;
  } = $props();

  let apps = $state<RunningApp[] | null>(null);
  let typed = $state("");
  let error = $state("");

  function load() {
    error = "";
    runningAppsList().then(
      (list) => (apps = list),
      (e: unknown) => (error = refusalText(e)),
    );
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    const exe = typed.trim();
    if (!/^[^\\/:*?"<>|]+\.exe$/i.test(exe)) {
      error = refusalText("invalidAppName");
      return;
    }
    onpick(exe, null);
  }

  onMount(load);
</script>

<div class="tab-page">
  <h2>{t("perApp.addTitle")}</h2>
  <div class="group">
    <div class="buttons heading">
      <span>{t("perApp.running")}</span>
      <button type="button" onclick={load}>{t("perApp.refresh")}</button>
    </div>
    {#if apps && apps.length === 0}
      <p class="hint">{t("perApp.runningNone")}</p>
    {:else if apps}
      <ul class="apps">
        {#each apps as app (app.exe)}
          <li>
            <button type="button" onclick={() => onpick(app.exe, app.appName)}>
              {app.appName}
              <span class="exe">{app.exe}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
  <form class="group" onsubmit={submit}>
    <label class="field">
      {t("perApp.typeExe")}
      <input bind:value={typed} spellcheck="false" autocomplete="off" placeholder={t("perApp.typeExeHint")} />
    </label>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    <div class="buttons">
      <button type="submit" class="primary" disabled={!typed.trim()}>{t("perApp.next")}</button>
      <button type="button" onclick={oncancel}>{t("form.cancel")}</button>
    </div>
  </form>
</div>

<style>
  .heading {
    justify-content: space-between;
    font-size: 12px;
  }

  .apps {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 16em;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  .apps button {
    width: 100%;
    text-align: left;
    border-color: transparent;
  }

  .apps button:hover,
  .apps button:focus-visible {
    border-color: var(--accent);
    outline: none;
  }

  .exe {
    margin-left: 6px;
    font-size: 11px;
    opacity: 0.6;
  }
</style>
