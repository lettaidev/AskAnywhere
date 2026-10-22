<script lang="ts">
  import { untrack } from "svelte";
  import { messageKey, t } from "../lib/i18n";
  import { type ProviderStatus, providerSave, settingsReset } from "../lib/ipc";

  // Temporary setup form (one OpenAI-compatible provider) until the settings window's
  // provider form exists. The key field is write-only: the saved key is never shown.

  let {
    status,
    onsaved,
    onreset,
    oncancel,
  }: {
    status: ProviderStatus | null;
    onsaved: () => void;
    /** Settings were reset to defaults: reload the status. */
    onreset: () => void;
    oncancel: () => void;
  } = $props();

  // Initial values only: the form is edited locally, then saved.
  let baseUrl = $state(untrack(() => status?.baseUrl ?? "https://api.openai.com/v1"));
  let model = $state(untrack(() => status?.model ?? ""));
  let apiKey = $state("");
  let error = $state("");
  let saving = $state(false);
  let confirmReset = $state(false);
  // The saved key belongs to the saved URL; another URL needs its own key.
  const keyKept = $derived(
    !!status?.hasKey && baseUrl.trim().replace(/\/+$/, "") === status.baseUrl,
  );

  function reset() {
    confirmReset = false;
    settingsReset().then(onreset, (code: unknown) => {
      error = t(messageKey(`provider.error.${String(code)}`, "provider.error.notSaved"));
    });
  }

  function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    saving = true;
    error = "";
    providerSave(baseUrl, model, apiKey || null).then(
      () => {
        apiKey = "";
        saving = false;
        onsaved();
      },
      (code: unknown) => {
        saving = false;
        error = t(messageKey(`provider.error.${String(code)}`, "provider.error.notSaved"));
      },
    );
  }
</script>

<form class="setup" {onsubmit} aria-label={t("provider.title")}>
  <h2>{t("provider.title")}</h2>
  {#if status?.readOnly}
    <p class="error" role="alert">{t("provider.readOnly")}</p>
    <div class="buttons">
      {#if confirmReset}
        <button type="button" onclick={reset}>{t("provider.resetConfirm")}</button>
        <button type="button" onclick={() => (confirmReset = false)}>{t("provider.cancel")}</button>
      {:else}
        <button type="button" onclick={() => (confirmReset = true)}>{t("provider.reset")}</button>
      {/if}
    </div>
  {/if}
  <label>
    {t("provider.baseUrl")}
    <input bind:value={baseUrl} type="url" required spellcheck="false" autocomplete="off" />
  </label>
  <label>
    {t("provider.model")}
    <input bind:value={model} required spellcheck="false" autocomplete="off" />
  </label>
  <label>
    {t("provider.apiKey")}
    <input
      bind:value={apiKey}
      type="password"
      autocomplete="off"
      placeholder={keyKept ? t("provider.apiKeySaved") : ""}
    />
  </label>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  <div class="buttons">
    <button type="submit" disabled={saving || status?.readOnly}>{t("provider.save")}</button>
    <button type="button" onclick={oncancel}>{t("provider.cancel")}</button>
  </div>
</form>

<style>
  .setup {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  h2 {
    margin: 0;
    font-size: 14px;
  }

  label {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
  }

  input {
    padding: 5px 8px;
    font: inherit;
    font-size: 13px;
    color: inherit;
    background: transparent;
    border: 1px solid var(--border);
    border-radius: 4px;
    outline: none;
  }

  input:focus {
    border-color: var(--accent);
  }

  .error {
    margin: 0;
    font-size: 12px;
    color: var(--warn);
  }

  .buttons {
    display: flex;
    gap: 6px;
  }

  button {
    padding: 4px 12px;
    font: inherit;
    font-size: 13px;
    color: inherit;
    background: transparent;
    border: 1px solid var(--border);
    border-radius: 4px;
  }

  button[type="submit"] {
    color: #ffffff;
    background: var(--accent);
    border-color: var(--accent);
  }

  button:disabled {
    opacity: 0.4;
  }
</style>
