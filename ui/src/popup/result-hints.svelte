<script lang="ts">
  import { messageKey, t } from "../lib/i18n";
  import type { SessionView } from "../lib/ipc";
  import { canApply, isFinished, isScreen } from "./result-state";

  let { view, hasAnswer }: { view: SessionView; hasAnswer: boolean } = $props();

  // A screen area never offers Replace (no button), so only Insert below can be off.
  const screen = $derived(isScreen(view));
  /** Why Replace / Insert below are off for this answer (objects, spreadsheet cells). */
  const blocked = $derived((screen ? null : view.replaceBlocked) ?? view.insertBlocked);
</script>

<!-- Why an action will behave differently than its label says; shown above the footer. -->
{#if view.interacted && view.pasteAllowed && !screen && isFinished(view)}
  <p class="hint">{t("actions.replaceCopies")}</p>
{/if}
{#if blocked && view.pasteAllowed && canApply(view, hasAnswer)}
  <p class="hint">{t(messageKey(`refused.${blocked}`, "refused.pasteNotAllowed"))}</p>
{/if}

<style>
  .hint {
    margin: 0;
    padding: 6px 16px;
    font-size: 12px;
    color: var(--warn);
    background: var(--warn-soft);
    border-top: 1px solid var(--border-soft);
  }
</style>
