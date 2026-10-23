<script lang="ts">
  import { messageKey, t } from "../lib/i18n";
  import type { ApplyAction, SessionView } from "../lib/ipc";

  let {
    view,
    hasAnswer,
    onapply,
    onregenerate,
    onstop,
  }: {
    view: SessionView;
    hasAnswer: boolean;
    onapply: (action: ApplyAction) => void;
    onregenerate: () => void;
    onstop: () => void;
  } = $props();

  const finished = $derived(["done", "failed", "stopped"].includes(view.state));
  const canApply = $derived(finished && hasAnswer);
  const isDefault = (action: ApplyAction) => view.defaultAction === action;
  /** Why Replace / Insert below are off for this answer (objects, spreadsheet cells). */
  const blocked = $derived(view.replaceBlocked ?? view.insertBlocked);
</script>

<div class="actions">
  {#if view.state === "streaming"}
    <button type="button" onclick={onstop}>{t("actions.stop")} <kbd>Esc</kbd></button>
  {:else}
    {#if view.pasteAllowed}
      <button
        type="button"
        class:primary={isDefault("replace")}
        disabled={!canApply || !!view.replaceBlocked}
        onclick={() => onapply("replace")}
      >
        {t("actions.replace")}
        {#if isDefault("replace")}<kbd>Enter</kbd>{/if}
      </button>
      <button
        type="button"
        disabled={!canApply || !!view.insertBlocked}
        onclick={() => onapply("insertBelow")}
      >
        {t("actions.insertBelow")} <kbd>Ctrl+Enter</kbd>
      </button>
    {/if}
    <button
      type="button"
      class:primary={isDefault("copy")}
      disabled={!canApply}
      onclick={() => onapply("copy")}
    >
      {t("actions.copy")}
      <kbd>{isDefault("copy") ? "Enter" : "Ctrl+Shift+C"}</kbd>
    </button>
    <button type="button" disabled={!finished} onclick={onregenerate}>
      {t(view.state === "failed" ? "actions.retry" : "actions.regenerate")} <kbd>Ctrl+R</kbd>
    </button>
  {/if}
</div>
{#if view.interacted && view.pasteAllowed && finished}
  <p class="hint">{t("actions.replaceCopies")}</p>
{/if}
{#if blocked && view.pasteAllowed && canApply}
  <p class="hint">{t(messageKey(`refused.${blocked}`, "refused.pasteNotAllowed"))}</p>
{/if}

<style>
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  button {
    display: flex;
    gap: 6px;
    align-items: center;
    padding: 4px 10px;
    font: inherit;
    font-size: 13px;
    color: inherit;
    background: transparent;
    border: 1px solid var(--border);
    border-radius: 4px;
  }

  button.primary {
    color: #ffffff;
    background: var(--accent);
    border-color: var(--accent);
  }

  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  button:disabled {
    opacity: 0.4;
  }

  kbd {
    font: inherit;
    font-size: 11px;
    opacity: 0.75;
  }

  .hint {
    margin: 0;
    font-size: 12px;
    color: var(--warn);
  }
</style>
