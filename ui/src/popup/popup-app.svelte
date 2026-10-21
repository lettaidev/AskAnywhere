<script lang="ts">
  import { handlePopupKey } from "./popup-keys";

  function onkeydown(event: KeyboardEvent) {
    if (handlePopupKey(event)) event.preventDefault();
  }
</script>

<svelte:window {onkeydown} />

<main class="popup">
  <p>AskAnywhere</p>
</main>

<style>
  :global(html, body) {
    margin: 0;
    font-family: "Segoe UI Variable", "Segoe UI", system-ui, sans-serif;
    font-size: 14px;
    color: #1f1f1f;
    background: #ffffff;
  }

  @media (prefers-color-scheme: dark) {
    :global(html, body) {
      color: #f3f3f3;
      background: #202020;
    }
  }

  .popup {
    padding: 12px;
  }
</style>
