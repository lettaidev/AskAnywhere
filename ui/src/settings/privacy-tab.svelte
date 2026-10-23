<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import {
    historyClear,
    type PrivacyView,
    privacyView,
    refusalText,
    type SettingChange,
    settingSet,
  } from "../lib/settings-client";

  // Privacy tab: what the AI is told about the app, whether selections may be read by
  // copying (Ctrl+C), and the local answer history. Each control saves on change; turning
  // history off offers to delete what was saved.

  let view = $state<PrivacyView | null>(null);
  let error = $state("");
  let confirmingClear = $state(false);
  let cleared = $state(false);

  async function setHistory(on: boolean) {
    cleared = false;
    await set({ kind: "historyEnabled", value: on });
    confirmingClear = !on;
  }

  async function clearHistory() {
    error = "";
    confirmingClear = false;
    try {
      await historyClear();
      cleared = true;
    } catch (e) {
      error = refusalText(e);
    }
  }

  async function load() {
    view = await privacyView();
  }

  async function set(change: SettingChange) {
    error = "";
    try {
      await settingSet(change);
    } catch (e) {
      error = refusalText(e);
    }
    await load().catch((e: unknown) => (error = refusalText(e)));
  }

  onMount(() => {
    load().catch((e: unknown) => (error = refusalText(e)));
  });
</script>

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}
{#if view}
  <section class="group">
    <label class="inline">
      <input
        type="checkbox"
        checked={view.shareAppName}
        disabled={view.readOnly}
        onchange={(e) => set({ kind: "shareAppName", value: e.currentTarget.checked })}
      />
      {t("privacy.appName")}
    </label>
    <p class="hint">{t("privacy.appNameHint")}</p>
  </section>

  <section class="group">
    <label class="inline">
      <input
        type="checkbox"
        checked={view.captureUiaOnly}
        disabled={view.readOnly}
        onchange={(e) => set({ kind: "captureUiaOnly", value: e.currentTarget.checked })}
      />
      {t("privacy.uiaOnly")}
    </label>
    <p class="hint">{t("privacy.uiaOnlyHint")}</p>
  </section>

  <section class="group">
    <label class="inline">
      <input
        type="checkbox"
        checked={view.historyEnabled}
        disabled={view.readOnly}
        onchange={(e) => setHistory(e.currentTarget.checked)}
      />
      {t("privacy.history")}
    </label>
    <p class="hint">{t("privacy.historyHint")}</p>
    <div class="buttons">
      {#if confirmingClear}
        <button type="button" class="danger" onclick={clearHistory}>{t("privacy.historyClearConfirm")}</button>
        <button type="button" onclick={() => (confirmingClear = false)}>{t("form.cancel")}</button>
      {:else}
        <button type="button" onclick={() => ((confirmingClear = true), (cleared = false))}>
          {t("privacy.historyClear")}
        </button>
      {/if}
      {#if cleared}<span class="hint" role="status">{t("privacy.historyCleared")}</span>{/if}
    </div>
  </section>
{/if}
