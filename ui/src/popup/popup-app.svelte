<script lang="ts">
  import { onMount } from "svelte";
  import {
    type ApplyMode,
    type CaptureView,
    onPopupApplyFailed,
    onPopupCapturing,
    onPopupHidden,
    onPopupShown,
    popupApply,
    popupCaptureState,
    popupFramePresented,
  } from "../lib/ipc";
  import { applyFailedText, captureStatusText } from "./capture-status-text";
  import { reportFirstFrame } from "./popup-frame-report";
  import { handlePopupKey } from "./popup-keys";

  // Spike UI: captured selection + uppercase stand-in result with Replace / Insert below /
  // Copy, plus a prompt box for IME testing. The real popup UI (commands, streaming answer)
  // replaces it.
  let focused = $state(true);
  let prompt = $state("");
  let capture = $state<CaptureView | null>(null);
  let notice = $state("");
  let input: HTMLTextAreaElement | undefined = $state();
  const canApply = $derived(capture?.status === "selected" && capture.pasteAllowed);

  function onkeydown(event: KeyboardEvent) {
    if (handlePopupKey(event)) event.preventDefault();
  }

  function onfocus() {
    focused = true;
    input?.focus();
  }

  function apply(mode: ApplyMode) {
    notice = "";
    popupApply(mode).catch((error: unknown) => {
      notice = `Paste not started: ${String(error)}`;
    });
  }

  function copyResult() {
    if (!capture?.result) return;
    navigator.clipboard.writeText(capture.result).then(
      () => (notice = "Copied"),
      () => (notice = "Copy failed"),
    );
  }

  function loadCapture(seq: number) {
    popupCaptureState()
      .then((view) => {
        if (view.seq === seq) capture = view;
      })
      .catch((error: unknown) => console.error("popup_capture_state failed", error));
  }

  onMount(() => {
    // Page loaded (hidden): startup measurement. No rAF — hidden pages may not paint.
    popupFramePresented(0, document.hasFocus()).catch((error: unknown) =>
      console.error("popup_frame_presented failed", error),
    );
    const unlisteners = [
      onPopupCapturing((seq) => {
        capture = {
          seq,
          status: "capturing",
          detail: null,
          selection: null,
          result: null,
          pasteAllowed: false,
        };
        notice = "";
      }),
      onPopupShown(({ seq, focused: activated }) => {
        focused = activated;
        if (activated) input?.focus();
        loadCapture(seq);
        // Window activation is verified in Rust; the webview's own focus is checked here.
        reportFirstFrame(
          seq,
          () => document.hasFocus(),
          (hasFocus) => {
            if (!hasFocus) focused = false;
          },
        );
      }),
      onPopupApplyFailed(({ seq, outcome }) => {
        if (capture?.seq === seq) notice = applyFailedText(outcome);
      }),
      onPopupHidden(() => {
        prompt = "";
        capture = null;
        notice = "";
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
  <p class="status" role="status">{captureStatusText(capture)}</p>
  {#if capture?.selection}
    <pre class="text" aria-label="Selected text">{capture.selection}</pre>
    <pre class="text result" aria-label="Result">{capture.result}</pre>
  {/if}
  <div class="actions">
    <button type="button" disabled={!canApply} onclick={() => apply("replace")}>Replace</button>
    <button type="button" disabled={!canApply} onclick={() => apply("insertBelow")}>
      Insert below
    </button>
    <button type="button" disabled={!capture?.result} onclick={copyResult}>Copy</button>
  </div>
  {#if notice}
    <p class="hint" role="alert">{notice}</p>
  {/if}
  <textarea
    bind:this={input}
    bind:value={prompt}
    rows="2"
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
    gap: 6px;
    padding: 10px 12px;
  }

  .unfocused textarea {
    opacity: 0.6;
  }

  .hint,
  .status {
    margin: 0;
    font-size: 12px;
    opacity: 0.8;
  }

  .text {
    max-height: 3.6em;
    margin: 0;
    padding: 4px 6px;
    overflow: auto;
    font: inherit;
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    border-radius: 4px;
    background: color-mix(in srgb, currentColor 6%, transparent);
  }

  .result {
    font-weight: 600;
  }

  .actions {
    display: flex;
    gap: 6px;
  }

  button {
    padding: 4px 10px;
    font: inherit;
    font-size: 13px;
    color: inherit;
    background: transparent;
    border: 1px solid color-mix(in srgb, currentColor 30%, transparent);
    border-radius: 4px;
  }

  button:focus-visible {
    border-color: #2563eb;
    outline: none;
  }

  button:disabled {
    opacity: 0.4;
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
