<script lang="ts">
  import Icon from "../lib/icon.svelte";
  import { t } from "../lib/i18n";
  import type { SessionView } from "../lib/ipc";
  import { captureStatus } from "./capture-status";

  let { view }: { view: SessionView | null } = $props();

  const status = $derived(captureStatus(view));
  /** Selections can be 100k characters; the tooltip shows the start. */
  const TOOLTIP_MAX = 500;
  /** First line of the selection; the whole text is what the commands work on. */
  const preview = $derived(view?.selection?.trim().split(/\r?\n/, 1)[0] ?? "");
</script>

<!-- The context line above the prompt: what was read from the app, or the screen area. It
     lies in the popup header, which is the frameless window's drag area. -->
<section class="context" aria-label={t("capture.context")}>
  <span class="tag">{t("capture.context")}</span>
  {#if view?.image}
    <!-- No pointer events: the header stays the window's drag area. No alt text: the status
         next to it says "Screen area". -->
    <img class="thumb" src={view.image} alt="" draggable="false" />
  {:else if preview}
    <span class="preview" title={view?.selection?.slice(0, TOOLTIP_MAX) ?? ""}>
      <Icon name="fileText" size={12} />
      <span class="clip">{preview}</span>
    </span>
    <span class="dot" aria-hidden="true">•</span>
  {/if}
  <!-- A locked popup says it in large type below, in place of the prompt. -->
  <span class="status" role="status">
    {view?.locked ? "" : status}
    {#if view && !view.pasteAllowed && view.capture === "selected"}
      · <span class="copy-only">{t("capture.copyOnly")}</span>
    {:else if view && !view.pasteAllowed && view.capture === "screen"}
      · <span class="copy-only">{t("capture.copyOnlyScreen")}</span>
    {/if}
  </span>
</section>

<style>
  .context {
    display: flex;
    gap: 8px;
    align-items: center;
    min-width: 0;
    font-size: 12px;
    color: var(--fg-2);
    user-select: none;
  }

  .tag {
    flex-shrink: 0;
    padding: 1px 6px;
    font-size: 10px;
    font-weight: 600;
    color: var(--fg-3);
    letter-spacing: 0.06em;
    text-transform: uppercase;
    background: var(--surface);
    border: 1px solid var(--border-soft);
    border-radius: 4px;
  }

  .thumb {
    flex-shrink: 0;
    max-width: 120px;
    max-height: 40px;
    object-fit: contain;
    border: 1px solid var(--border-soft);
    border-radius: 4px;
    pointer-events: none;
  }

  .preview {
    display: flex;
    gap: 4px;
    align-items: center;
    min-width: 0;
    max-width: 55%;
  }

  .clip {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dot {
    color: var(--fg-3);
    opacity: 0.6;
  }

  .status {
    overflow: hidden;
    color: var(--accent);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .copy-only {
    color: var(--warn);
  }
</style>
