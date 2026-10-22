<script lang="ts">
  import { onDestroy } from "svelte";
  import { t } from "../lib/i18n";
  import { type ErrorView, openLink, type SessionState } from "../lib/ipc";
  import { renderMarkdown, throttleLatest } from "../lib/markdown-renderer";
  import { errorText, SETUP_ERRORS } from "../lib/error-text";

  let {
    answer,
    sessionState,
    thinking,
    error,
    onsetup,
  }: {
    answer: string;
    sessionState: SessionState;
    /** The model reasons before its first text. */
    thinking: boolean;
    error: ErrorView | null;
    /** Opens the settings window (provider setup). */
    onsetup: () => void;
  } = $props();

  // One render throttle (~60 ms) for streaming Markdown; the output is sanitized.
  let html = $state("");
  let pendingLink = $state<string | null>(null);
  let box: HTMLDivElement | undefined = $state();
  const renderer = throttleLatest((markdown: string) => {
    html = renderMarkdown(markdown);
    if (sessionState === "streaming") queueMicrotask(() => box?.scrollTo({ top: box.scrollHeight }));
  }, 60);

  $effect(() => {
    renderer.schedule(answer);
    if (sessionState !== "streaming") renderer.flush();
  });
  onDestroy(() => renderer.cancel());

  // Links never navigate the popup: a click asks first, then opens the system browser.
  function onclick(event: MouseEvent) {
    const link = (event.target as Element).closest("a");
    if (!link) return;
    event.preventDefault();
    pendingLink = link.getAttribute("href");
  }

  function open() {
    if (pendingLink) {
      openLink(pendingLink).catch((e: unknown) => console.error("open_link failed", e));
    }
    pendingLink = null;
  }
</script>

<section class="response" aria-label={t("answer.label")} aria-busy={sessionState === "streaming"}>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="answer" bind:this={box} {onclick}>{@html html}</div>
  {#if sessionState === "streaming"}
    <p class="meta" role="status">
      {t(thinking && answer === "" ? "answer.thinking" : "answer.streaming")}
    </p>
  {:else if sessionState === "stopped"}
    <p class="meta" role="status">{t("answer.stopped")}</p>
  {/if}
  {#if error}
    <div class="error" role="alert">
      <p>{errorText(error)}</p>
      {#if error.detail}
        <p class="detail">{error.detail}</p>
      {/if}
      {#if SETUP_ERRORS.includes(error.code)}
        <button type="button" onclick={onsetup}>{t("error.setUp")}</button>
      {/if}
    </div>
  {/if}
  {#if pendingLink}
    <div class="confirm" role="alertdialog" aria-label={t("link.confirm")}>
      <p>{t("link.confirm")}</p>
      <p class="detail">{pendingLink}</p>
      <button type="button" onclick={open}>{t("link.open")}</button>
      <button type="button" onclick={() => (pendingLink = null)}>{t("link.cancel")}</button>
    </div>
  {/if}
</section>

<style>
  .response {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-height: 0;
  }

  .answer {
    max-height: 190px;
    overflow: auto;
    overflow-wrap: anywhere;
    line-height: 1.45;
  }

  .answer :global(p),
  .answer :global(ul),
  .answer :global(ol),
  .answer :global(pre),
  .answer :global(blockquote) {
    margin: 0 0 6px;
  }

  .answer :global(pre),
  .answer :global(code) {
    font-family: "Cascadia Mono", Consolas, monospace;
    font-size: 12px;
    background: var(--surface);
  }

  .answer :global(pre) {
    padding: 6px;
    overflow: auto;
    border-radius: 4px;
  }

  .meta {
    margin: 0;
    font-size: 12px;
    opacity: 0.7;
  }

  .error,
  .confirm {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 8px;
    align-items: center;
    padding: 6px 8px;
    font-size: 13px;
    border-radius: 4px;
    background: var(--surface);
  }

  .error {
    border-left: 3px solid var(--warn);
  }

  .error p,
  .confirm p {
    flex-basis: 100%;
    margin: 0;
  }

  .detail {
    font-size: 12px;
    opacity: 0.8;
    overflow-wrap: anywhere;
  }

  button {
    padding: 2px 8px;
    font: inherit;
    font-size: 12px;
    color: inherit;
    background: transparent;
    border: 1px solid var(--border);
    border-radius: 4px;
  }
</style>
