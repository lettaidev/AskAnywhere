<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import { openLink } from "../lib/ipc";
  import ProviderForm from "../lib/provider-form.svelte";
  import { providersList, refusalText } from "../lib/settings-client";

  // Guide step 2: connect an AI provider (the settings window's own form: Test connection,
  // key stored in Windows Credential Manager). Already set up → just go on. No key → the
  // free Gemini tier, opened in the browser.

  const GEMINI_KEY_PAGE = "https://aistudio.google.com/apikey";

  let { onnext, onback }: { onnext: () => void; onback: () => void } = $props();

  let ready = $state<boolean | null>(null);
  let readOnly = $state(false);
  let error = $state("");

  onMount(() => {
    providersList().then(
      (view) => {
        ready = view.providers.length > 0;
        readOnly = view.readOnly;
      },
      (e: unknown) => {
        ready = false;
        error = refusalText(e);
      },
    );
  });

  function openKeyPage() {
    openLink(GEMINI_KEY_PAGE).catch(() => (error = t("onboarding.linkFailed", { url: GEMINI_KEY_PAGE })));
  }
</script>

<section class="group">
  <h2>{t("onboarding.providerTitle")}</h2>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#if ready}
    <p class="ok">{t("onboarding.providerReady")}</p>
    <div class="buttons">
      <button type="button" onclick={onback}>{t("onboarding.back")}</button>
      <button type="button" class="primary" onclick={onnext}>{t("onboarding.next")}</button>
    </div>
  {:else if ready === false}
    <p class="hint">{t("onboarding.providerHint")}</p>
    <p class="hint">
      {t("onboarding.noKey")}
      <button type="button" class="link" onclick={openKeyPage}>{t("onboarding.geminiKey")}</button>
    </p>
    <ProviderForm initial={null} {readOnly} onsaved={onnext} oncancel={onback} />
  {/if}
</section>

<style>
  .link {
    padding: 0;
    font: inherit;
    color: var(--accent);
    text-decoration: underline;
    background: none;
    border: none;
    cursor: pointer;
  }
</style>
