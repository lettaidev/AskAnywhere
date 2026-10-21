<script lang="ts">
  import { onMount } from "svelte";
  import { onPopupHidden, onPopupShown, popupFramePresented } from "../lib/ipc";
  import { reportFirstFrame } from "./popup-frame-report";
  import { handlePopupKey } from "./popup-keys";

  // Spike UI: prompt box for IME testing plus focus state. The real popup UI (commands,
  // streaming answer, Replace/Insert/Copy) replaces it.
  let focused = $state(true);
  let prompt = $state("");
  let input: HTMLTextAreaElement | undefined = $state();

  function onkeydown(event: KeyboardEvent) {
    if (handlePopupKey(event)) event.preventDefault();
  }

  function onfocus() {
    focused = true;
    input?.focus();
  }

  onMount(() => {
    // Page loaded (hidden): startup measurement. No rAF — hidden pages may not paint.
    popupFramePresented(0, document.hasFocus()).catch((error: unknown) =>
      console.error("popup_frame_presented failed", error),
    );
    const unlisteners = [
      onPopupShown(({ seq, focused: activated }) => {
        focused = activated;
        if (activated) input?.focus();
        // Window activation is verified in Rust; the webview's own focus is checked here.
        reportFirstFrame(
          seq,
          () => document.hasFocus(),
          (hasFocus) => {
            if (!hasFocus) focused = false;
          },
        );
      }),
      onPopupHidden(() => {
        prompt = "";
      }),
    ];
    return () => {
      for (const unlisten of unlisteners) void unlisten.then((stop) => stop());
    };
  });
</script>

<svelte:window {onkeydown} {onfocus} />

<main class="popup" class:unfocused={!focused}>
  {#if !focused}
    <p class="hint" role="status">Click to focus</p>
  {/if}
  <textarea
    bind:this={input}
    bind:value={prompt}
    rows="4"
    placeholder="Ask anything…"
    aria-label="Prompt"
    spellcheck="false"
  ></textarea>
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
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
  }

  .unfocused textarea {
    opacity: 0.6;
  }

  .hint {
    margin: 0;
    font-size: 12px;
    opacity: 0.8;
  }

  textarea {
    box-sizing: border-box;
    width: 100%;
    resize: none;
    padding: 8px;
    font: inherit;
    color: inherit;
    background: transparent;
    border: 1px solid color-mix(in srgb, currentColor 30%, transparent);
    border-radius: 6px;
    outline: none;
  }

  textarea:focus {
    border-color: #2563eb;
  }
</style>
