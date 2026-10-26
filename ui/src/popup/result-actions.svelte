<script lang="ts">
  import Icon, { type IconName } from "../lib/icon.svelte";
  import { t } from "../lib/i18n";
  import type { ApplyAction, SessionView } from "../lib/ipc";
  import { canApply, isFinished, isScreen } from "./result-state";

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

  const finished = $derived(isFinished(view));
  const applicable = $derived(canApply(view, hasAnswer));
  const isDefault = (action: ApplyAction) => view.defaultAction === action;
  // A screen area: nothing was selected in the app, so no Replace; Insert pastes at the caret.
  const screen = $derived(isScreen(view));
</script>

{#snippet action(icon: IconName, label: string, key: string, onclick: () => void, disabled = false, primary = false)}
  <button type="button" class:primary {disabled} {onclick}>
    <Icon name={icon} size={13} />
    {label}
    <kbd>{key}</kbd>
  </button>
{/snippet}

<!-- The footer's action bar: what to do with the answer, each with its shortcut. -->
<div class="actions">
  <!-- Compact key glyphs keep the bar on one line: ↵ Enter, ⇧ Shift. -->
  {#if view.state === "streaming"}
    {@render action("stop", t("actions.stop"), "Esc", onstop)}
  {:else}
    {#if view.pasteAllowed}
      {#if !screen}
        {@render action(
          "replace",
          t("actions.replace"),
          isDefault("replace") ? "↵" : "",
          () => onapply("replace"),
          !applicable || !!view.replaceBlocked,
          isDefault("replace"),
        )}
      {/if}
      {@render action(
        "insertBelow",
        t(screen ? "actions.insert" : "actions.insertBelow"),
        "Ctrl ↵",
        () => onapply("insertBelow"),
        !applicable || !!view.insertBlocked,
      )}
    {/if}
    {@render action(
      "copy",
      t("actions.copy"),
      isDefault("copy") ? "↵" : "Ctrl ⇧ C",
      () => onapply("copy"),
      !applicable,
      isDefault("copy"),
    )}
    {@render action(
      "regenerate",
      t(view.state === "failed" ? "actions.retry" : "actions.regenerate"),
      "Ctrl R",
      onregenerate,
      !finished,
    )}
  {/if}
</div>

<style>
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    align-items: center;
    min-width: 0;
  }

  button {
    display: flex;
    gap: 6px;
    align-items: center;
    padding: 4px 8px;
    font: inherit;
    font-size: 12px;
    color: var(--fg-2);
    white-space: nowrap;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 6px;
    transition:
      background 0.15s,
      color 0.15s;
  }

  button:hover:not(:disabled) {
    color: var(--fg);
    background: var(--surface);
  }

  button.primary {
    color: var(--accent-text);
    background: var(--accent-soft);
    border-color: var(--accent-line);
  }

  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  button:disabled {
    opacity: 0.4;
  }

  kbd {
    font-size: 10px;
    color: var(--fg-3);
  }

  kbd:empty {
    display: none;
  }
</style>
