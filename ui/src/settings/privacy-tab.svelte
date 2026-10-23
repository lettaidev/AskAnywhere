<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import {
    type PrivacyView,
    privacyView,
    refusalText,
    type SettingChange,
    settingSet,
  } from "../lib/settings-client";

  // Privacy tab: what the AI is told about the app, whether selections may be read by
  // copying (Ctrl+C), and what Windows keeps of such copies. Each control saves on change.

  let view = $state<PrivacyView | null>(null);
  let error = $state("");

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
    <h2>{t("privacy.clipboard")}</h2>
    {#if view.clipboardHistory || view.clipboardCloudSync}
      {#if view.clipboardHistory}<p>{t("privacy.historyOn")}</p>{/if}
      {#if view.clipboardCloudSync}<p>{t("privacy.cloudOn")}</p>{/if}
      <p class="hint">{t("privacy.keepsCopies")}</p>
    {:else}
      <p class="hint">{t("privacy.keepsNothing")}</p>
    {/if}
    {#if view.clipboardHistoryAck}
      <div class="buttons">
        <span class="hint">{t("privacy.consentGiven")}</span>
        <button
          type="button"
          disabled={view.readOnly}
          onclick={() => set({ kind: "clipboardHistoryAck", value: false })}
        >
          {t("privacy.consentAsk")}
        </button>
      </div>
    {/if}
  </section>
{/if}
