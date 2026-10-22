<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import { refusalText, settingSet, settingsGeneral } from "../lib/settings-client";
  import ProvidersSection from "./providers-section.svelte";

  // AI tab: providers, then the rules sent before every command. The "text is data" rule is
  // added by Rust whatever the user writes here.

  let rules = $state("");
  let defaultRules = $state("");
  let readOnly = $state(false);
  let status = $state<{ ok: boolean; text: string } | null>(null);
  let busy = $state(false);

  async function load() {
    const view = await settingsGeneral();
    rules = view.aiRules;
    defaultRules = view.aiRulesDefault;
    readOnly = view.readOnly;
  }

  async function save(value: string | null) {
    busy = true;
    status = null;
    try {
      await settingSet({ kind: "aiRules", value });
      await load();
      status = { ok: true, text: t("ai.rulesSaved") };
    } catch (e) {
      status = { ok: false, text: refusalText(e) };
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    load().catch((e: unknown) => (status = { ok: false, text: refusalText(e) }));
  });
</script>

<ProvidersSection />

<section class="group">
  <h2>{t("ai.rules")}</h2>
  <p class="hint">{t("ai.rulesHint")}</p>
  <textarea bind:value={rules} rows="6" maxlength="4000" disabled={readOnly} aria-label={t("ai.rules")}></textarea>
  <div class="buttons">
    <button type="button" class="primary" disabled={busy || readOnly} onclick={() => save(rules)}>
      {t("ai.rulesSave")}
    </button>
    {#if rules !== defaultRules}
      <button type="button" disabled={busy || readOnly} onclick={() => save(null)}>{t("ai.rulesReset")}</button>
    {/if}
  </div>
  {#if status}
    <p class={status.ok ? "ok" : "error"} role={status.ok ? "status" : "alert"}>{status.text}</p>
  {/if}
</section>
