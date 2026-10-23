<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import { settingsGeneral } from "../lib/settings-client";
  import { applyPrefs, uiPrefs } from "../lib/ui-prefs";
  import ProviderStep from "./provider-step.svelte";
  import TryItStep from "./try-it-step.svelte";

  // First-run guide: welcome → provider and key → hotkey → try it in Notepad → done. Closing
  // the window at any step ends the guide for good (the app records it); Settings has
  // everything shown here.

  const STEPS = ["welcome", "provider", "hotkey", "tryIt", "done"] as const;
  type Step = (typeof STEPS)[number];

  let step = $state<Step>("welcome");
  let hotkey = $state("Ctrl+Alt+Space");
  let rendered = $state(0);

  const position = $derived(STEPS.indexOf(step));

  function go(offset: number) {
    step = STEPS[Math.min(Math.max(position + offset, 0), STEPS.length - 1)] ?? step;
  }

  function finish() {
    invoke<void>("close_onboarding").catch((e: unknown) => console.error("close failed", e));
  }

  onMount(() => {
    uiPrefs().then(
      (prefs) => {
        applyPrefs(prefs);
        rendered += 1;
      },
      (e: unknown) => console.error("ui_prefs failed", e),
    );
    settingsGeneral().then(
      (view) => (hotkey = view.hotkey),
      (e: unknown) => console.error("settings_general failed", e),
    );
  });
</script>

{#key rendered}
  <main class="tab-page">
    <p class="hint" aria-live="polite">{t("onboarding.progress", { step: position + 1, total: STEPS.length })}</p>
    {#if step === "welcome"}
      <section class="group">
        <h2>{t("onboarding.welcomeTitle")}</h2>
        <p>{t("onboarding.welcome")}</p>
        <p class="hint">{t("onboarding.welcomePrivacy")}</p>
        <div class="buttons">
          <button type="button" class="primary" onclick={() => go(1)}>{t("onboarding.start")}</button>
        </div>
      </section>
    {:else if step === "provider"}
      <ProviderStep onnext={() => go(1)} onback={() => go(-1)} />
    {:else if step === "hotkey"}
      <section class="group">
        <h2>{t("onboarding.hotkeyTitle")}</h2>
        <p>{t("onboarding.hotkey", { hotkey })}</p>
        <p><kbd>{hotkey}</kbd></p>
        <p class="hint">{t("onboarding.hotkeyChange")}</p>
        <div class="buttons">
          <button type="button" onclick={() => go(-1)}>{t("onboarding.back")}</button>
          <button type="button" class="primary" onclick={() => go(1)}>{t("onboarding.next")}</button>
        </div>
      </section>
    {:else if step === "tryIt"}
      <TryItStep {hotkey} onnext={() => go(1)} onback={() => go(-1)} />
    {:else}
      <section class="group">
        <h2>{t("onboarding.doneTitle")}</h2>
        <p>{t("onboarding.done")}</p>
        <p class="hint">{t("onboarding.doneTray")}</p>
        <div class="buttons">
          <button type="button" class="primary" onclick={finish}>{t("onboarding.finish")}</button>
        </div>
      </section>
    {/if}
  </main>
{/key}

<style>
  main {
    padding: 20px 24px;
  }
</style>
