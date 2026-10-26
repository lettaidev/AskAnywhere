<script lang="ts">
  import { onDestroy } from "svelte";
  import Icon from "../lib/icon.svelte";
  import { t } from "../lib/i18n";
  import { type ErrorView, openLink, type SessionState } from "../lib/ipc";
  import { renderMarkdown, throttleLatest } from "../lib/markdown-renderer";
  import { errorText, offersSetup } from "../lib/error-text";

  let {
    answer,
    sessionState,
    thinking,
    error,
    models,
    onsetup,
  }: {
    answer: string;
    sessionState: SessionState;
    /** The model reasons before its first text. */
    thinking: boolean;
    error: ErrorView | null;
    /** Models set up (all providers), for the image error's Settings button. */
    models: number;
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
  <div class="scroll" bind:this={box}>
    <div class="row">
      <div class="avatar" aria-hidden="true"><Icon name="bot" size={14} /></div>
      <div class="content">
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="answer" {onclick}>{@html html}</div>
        {#if sessionState === "streaming"}
          <p class="meta" role="status">
            <span class="dots" aria-hidden="true"><i></i><i></i><i></i></span>
            {t(thinking && answer === "" ? "answer.thinking" : "answer.streaming")}
          </p>
        {:else if sessionState === "stopped"}
          <p class="meta" role="status">{t("answer.stopped")}</p>
        {/if}
        {#if error}
          <div class="card error" role="alert">
            <Icon name="alert" size={14} />
            <div class="card-body">
              <p>{errorText(error)}</p>
              {#if error.detail}
                <p class="detail">{error.detail}</p>
              {/if}
              {#if offersSetup(error, models)}
                <div class="card-buttons">
                  <button type="button" class="primary" onclick={onsetup}>{t("error.setUp")}</button>
                </div>
              {/if}
            </div>
          </div>
        {/if}
        {#if pendingLink}
          <div class="card confirm" role="alertdialog" aria-label={t("link.confirm")}>
            <Icon name="externalLink" size={14} />
            <div class="card-body">
              <p>{t("link.confirm")}</p>
              <p class="detail">{pendingLink}</p>
              <div class="card-buttons">
                <button type="button" class="primary" onclick={open}>{t("link.open")}</button>
                <button type="button" onclick={() => (pendingLink = null)}>{t("link.cancel")}</button>
              </div>
            </div>
          </div>
        {/if}
      </div>
    </div>
  </div>
</section>

<style>
  .response {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    animation: rise-in 0.2s ease-out;
  }

  .scroll {
    flex: 1;
    min-height: 0;
    padding: 16px 20px;
    overflow: auto;
  }

  .row {
    display: flex;
    gap: 14px;
  }

  .avatar {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    margin-top: 1px;
    color: var(--on-accent);
    background: var(--avatar);
    border-radius: 50%;
    box-shadow: var(--avatar-glow);
  }

  .content {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }

  .answer {
    font-size: 14px;
    line-height: 1.6;
    color: var(--fg);
    overflow-wrap: anywhere;
  }

  .answer:empty {
    display: none;
  }

  .answer :global(:is(p, ul, ol, pre, blockquote, table, h1, h2, h3, h4)) {
    margin: 0 0 10px;
  }

  .answer :global(> :last-child) {
    margin-bottom: 0;
  }

  .answer :global(:is(h1, h2, h3, h4)) {
    font-size: 14px;
    font-weight: 600;
  }

  .answer :global(:is(ul, ol)) {
    padding-left: 20px;
  }

  .answer :global(code) {
    padding: 1px 5px;
    font-family: "Cascadia Mono", Consolas, monospace;
    font-size: 12px;
    color: var(--accent-text);
    background: var(--accent-soft);
    border-radius: 4px;
  }

  .answer :global(pre) {
    padding: 12px;
    overflow: auto;
    background: var(--code-bg);
    border: 1px solid var(--border-soft);
    border-radius: 8px;
  }

  .answer :global(pre code) {
    padding: 0;
    color: var(--fg);
    background: none;
  }

  .answer :global(blockquote) {
    padding-left: 12px;
    color: var(--fg-2);
    border-left: 2px solid var(--accent-line);
  }

  .answer :global(a) {
    color: var(--accent);
  }

  .answer :global(table) {
    border-collapse: collapse;
  }

  .answer :global(:is(th, td)) {
    padding: 4px 8px;
    border: 1px solid var(--border);
  }

  .answer :global(hr) {
    border: none;
    border-top: 1px solid var(--border);
  }

  .meta {
    display: flex;
    gap: 8px;
    align-items: center;
    margin: 0;
    font-size: 12px;
    color: var(--fg-3);
  }

  .dots {
    display: inline-flex;
    gap: 3px;
  }

  .dots i {
    width: 5px;
    height: 5px;
    background: var(--accent);
    border-radius: 50%;
    animation: blink 1.2s infinite ease-in-out;
  }

  .dots i:nth-child(2) {
    animation-delay: 0.15s;
  }

  .dots i:nth-child(3) {
    animation-delay: 0.3s;
  }

  @keyframes blink {
    0%,
    80%,
    100% {
      opacity: 0.25;
    }
    40% {
      opacity: 1;
    }
  }

  .card {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 10px 12px;
    font-size: 13px;
    background: var(--surface);
    border: 1px solid var(--border-soft);
    border-radius: 8px;
  }

  .card > :global(.icon) {
    margin-top: 2px;
  }

  .error {
    color: var(--fg);
    background: var(--warn-soft);
    border-color: color-mix(in srgb, var(--warn) 30%, transparent);
  }

  .error > :global(.icon) {
    color: var(--warn);
  }

  .confirm > :global(.icon) {
    color: var(--accent);
  }

  .card-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .card-body p {
    margin: 0;
  }

  .detail {
    font-size: 12px;
    color: var(--fg-2);
    overflow-wrap: anywhere;
  }

  .card-buttons {
    display: flex;
    gap: 6px;
    margin-top: 4px;
  }

  button {
    padding: 4px 10px;
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    color: var(--fg);
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 6px;
  }

  button:hover {
    background: var(--surface-hover);
  }

  button.primary {
    color: var(--on-accent);
    background: var(--accent-strong);
    border-color: var(--accent-strong);
  }

  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
</style>
