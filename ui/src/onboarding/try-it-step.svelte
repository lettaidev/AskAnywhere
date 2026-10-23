<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";

  // Guide step 4: try it for real in Notepad. The app tells this window when a result was
  // pasted or copied (`onboarding:try-it-done`, no text); the user may also skip.

  let { hotkey, onnext, onback }: { hotkey: string; onnext: () => void; onback: () => void } = $props();

  let done = $state(false);

  onMount(() => {
    const unlisten = listen("onboarding:try-it-done", () => (done = true));
    return () => void unlisten.then((stop) => stop());
  });
</script>

<section class="group">
  <h2>{t("onboarding.tryTitle")}</h2>
  <ol>
    <li>{t("onboarding.try1")}</li>
    <li>{t("onboarding.try2")}</li>
    <li>{t("onboarding.try3", { hotkey })}</li>
    <li>{t("onboarding.try4")}</li>
  </ol>
  {#if done}
    <p class="ok" role="status">{t("onboarding.tryDone")}</p>
  {:else}
    <p class="hint" role="status">{t("onboarding.tryWaiting")}</p>
  {/if}
  <div class="buttons">
    <button type="button" onclick={onback}>{t("onboarding.back")}</button>
    <button type="button" class:primary={done} onclick={onnext}>
      {t(done ? "onboarding.next" : "onboarding.skip")}
    </button>
  </div>
</section>

<style>
  ol {
    margin: 0;
    padding-left: 20px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
</style>
