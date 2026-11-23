<script lang="ts">
  // Launch screen: tells the user the app started (it has no window of its own until the
  // hotkey is pressed). Rust closes it after a few seconds; a click closes it now. It never
  // has keyboard focus (shown without activation), so there is no key to close it.
  import { t } from "../lib/i18n";
  import Icon from "../lib/icon.svelte";
  import { closeLaunchScreen } from "../lib/ipc";

  let { hotkey }: { hotkey: string | null } = $props();

  function close() {
    closeLaunchScreen().catch((e: unknown) => console.error("close_launch_screen failed", e));
  }
</script>

<!-- The whole window is one dismiss target. -->
<svelte:window onclick={close} />

<main class="launch" role="status" aria-live="polite">
  <span class="mark" aria-hidden="true"><Icon name="sparkles" size={26} /></span>
  <h1>{t("launch.running")}</h1>
  {#if hotkey}
    <p class="hotkey">{t("launch.hotkeyHint", { hotkey })}</p>
  {/if}
  <p class="tray">{t("launch.trayHint")}</p>
</main>

<style>
  :global(html),
  :global(body) {
    height: 100%;
    margin: 0;
    overflow: hidden;
  }

  .launch {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: center;
    justify-content: center;
    height: 100%;
    padding: 20px 24px;
    text-align: center;
    cursor: default;
    user-select: none;
    background: var(--card);
    animation: rise-in 0.2s ease-out;
  }

  .mark {
    display: flex;
    padding: 10px;
    margin-bottom: 6px;
    color: var(--on-accent);
    background: var(--avatar);
    border-radius: 14px;
    box-shadow: var(--avatar-glow);
  }

  h1 {
    margin: 0;
    font-size: 17px;
    font-weight: 600;
    color: var(--fg);
  }

  p {
    margin: 0;
    font-size: 13px;
  }

  .hotkey {
    color: var(--fg-2);
  }

  .tray {
    color: var(--fg-3);
  }
</style>
