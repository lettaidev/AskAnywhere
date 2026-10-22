<script lang="ts">
  import { onMount } from "svelte";
  import { messageKey, t } from "../lib/i18n";
  import ProviderForm from "../lib/provider-form.svelte";
  import {
    type ProvidersView,
    type ProviderView,
    providerDelete,
    providerSetDefault,
    providersList,
    settingsReset,
  } from "../lib/settings-client";

  // Settings window, AI providers page (General/Commands/Advanced tabs come later).
  // Changes apply to the next request: the popup reads settings per request.

  let view = $state<ProvidersView | null>(null);
  /** Provider being edited: a provider, "new", or nothing. */
  let editing = $state<ProviderView | "new" | null>(null);
  let confirmDelete = $state<string | null>(null);
  let confirmReset = $state(false);
  let error = $state("");

  async function load() {
    view = await providersList();
    if (view.providers.length === 0 && !view.readOnly) editing = "new";
  }

  function refused(code: unknown) {
    error = t(messageKey(`provider.error.${String(code)}`, "provider.error.notSaved"));
  }

  /** Runs a change, then reloads the list. */
  function change(action: Promise<unknown>) {
    error = "";
    action.then(() => load()).catch(refused);
  }

  function remove(id: string) {
    confirmDelete = null;
    change(providerDelete(id));
  }

  function reset() {
    confirmReset = false;
    change(settingsReset());
  }

  function saved() {
    editing = null;
    load().catch(refused);
  }

  onMount(() => {
    load().catch(refused);
  });
</script>

<main class="settings">
  <h1>{t("settings.providers")}</h1>
  <p class="hint">{t("settings.providersHint")}</p>
  {#if view?.readOnly}
    <div class="warning" role="alert">
      <p>{t("provider.readOnly")}</p>
      {#if confirmReset}
        <button type="button" onclick={reset}>{t("provider.resetConfirm")}</button>
        <button type="button" onclick={() => (confirmReset = false)}>{t("form.cancel")}</button>
      {:else}
        <button type="button" onclick={() => (confirmReset = true)}>{t("provider.reset")}</button>
      {/if}
    </div>
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if editing}
    <ProviderForm
      initial={editing === "new" ? null : editing}
      readOnly={!!view?.readOnly}
      onsaved={saved}
      oncancel={() => (editing = null)}
    />
  {:else if view}
    {#if view.providers.length === 0}
      <p>{t("settings.noProviders")}</p>
    {/if}
    <ul class="providers">
      {#each view.providers as provider (provider.id)}
        <li>
          <div class="summary">
            <strong>{provider.name}</strong>
            {#if provider.id === view.defaultId}<span class="badge">{t("settings.default")}</span>{/if}
            <span class="meta">
              {t(provider.apiFormat === "anthropic" ? "form.formatAnthropic" : "form.formatOpenai")} ·
              {provider.model} · {t(provider.hasKey ? "settings.keySaved" : "settings.noKey")}
            </span>
            <span class="meta url">{provider.baseUrl}</span>
          </div>
          <div class="buttons">
            {#if provider.id !== view.defaultId}
              <button type="button" disabled={view.readOnly} onclick={() => change(providerSetDefault(provider.id))}>
                {t("settings.makeDefault")}
              </button>
            {/if}
            <button type="button" onclick={() => (editing = provider)}>{t("settings.edit")}</button>
            {#if confirmDelete === provider.id}
              <button type="button" class="danger" onclick={() => remove(provider.id)}>
                {t("settings.deleteConfirm")}
              </button>
              <button type="button" onclick={() => (confirmDelete = null)}>{t("form.cancel")}</button>
            {:else}
              <button type="button" disabled={view.readOnly} onclick={() => (confirmDelete = provider.id)}>
                {t("settings.delete")}
              </button>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
    <button type="button" class="primary" disabled={view.readOnly} onclick={() => (editing = "new")}>
      {t("settings.add")}
    </button>
  {/if}
</main>

<style>
  .settings {
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-width: 640px;
    padding: 16px 20px;
  }

  h1 {
    margin: 0;
    font-size: 18px;
  }

  p {
    margin: 0;
  }

  .hint,
  .meta {
    font-size: 12px;
    opacity: 0.75;
  }

  .url {
    overflow-wrap: anywhere;
  }

  .warning {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
    padding: 8px;
    border-left: 3px solid var(--warn);
    background: var(--surface);
  }

  .warning p {
    flex-basis: 100%;
  }

  .error {
    color: var(--warn);
  }

  .providers {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .providers li {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    border: 1px solid var(--border);
    border-radius: 6px;
  }

  .summary {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 8px;
    align-items: baseline;
  }

  .summary .meta {
    flex-basis: 100%;
  }

  .badge {
    padding: 0 6px;
    font-size: 11px;
    color: #ffffff;
    background: var(--accent);
    border-radius: 8px;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  button {
    align-self: flex-start;
    padding: 4px 12px;
    font: inherit;
    font-size: 13px;
    color: inherit;
    background: transparent;
    border: 1px solid var(--border);
    border-radius: 4px;
  }

  button.primary {
    color: #ffffff;
    background: var(--accent);
    border-color: var(--accent);
  }

  button.danger {
    color: var(--warn);
    border-color: var(--warn);
  }

  button:disabled {
    opacity: 0.4;
  }
</style>
