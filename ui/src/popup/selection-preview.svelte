<script lang="ts">
  import { messageKey, t } from "../lib/i18n";
  import type { SessionView } from "../lib/ipc";

  let { view }: { view: SessionView | null } = $props();

  /** Same as `askanywhere_core::text_limits::MAX_INPUT_CHARS`. */
  const MAX_CHARS = 20000;

  const status = $derived.by(() => {
    switch (view?.capture) {
      case undefined:
        return "";
      case "capturing":
        return t("capture.capturing");
      case "selected":
        return t("capture.selected");
      case "empty":
        return t("capture.empty");
      case "unsupported":
        return t(messageKey(`unsupported.${view.captureDetail}`, "unsupported.noTarget"));
    }
  });
</script>

<section class="selection" aria-label={t("capture.selected")}>
  <p class="status" role="status">
    {status}
    {#if view && !view.pasteAllowed && view.capture === "selected"}
      · {t("capture.copyOnly")}
    {/if}
  </p>
  {#if view?.selection}
    <pre class="text">{view.selection}</pre>
  {/if}
  {#if view?.truncated}
    <p class="warn" role="alert">{t("capture.truncated", { max: MAX_CHARS })}</p>
  {/if}
</section>

<style>
  .selection {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .status,
  .warn {
    margin: 0;
    font-size: 12px;
    opacity: 0.8;
  }

  .warn {
    color: var(--warn);
    opacity: 1;
  }

  .text {
    max-height: 3.2em;
    margin: 0;
    padding: 4px 6px;
    overflow: hidden;
    font: inherit;
    font-size: 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    border-radius: 4px;
    background: var(--surface);
  }
</style>
