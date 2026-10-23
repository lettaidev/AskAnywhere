<script lang="ts">
  import CommandIcon from "../lib/command-icon.svelte";
  import { t } from "../lib/i18n";
  import type { CommandView } from "../lib/ipc";

  import { pinnedFirst } from "../lib/command-order";

  let {
    commands,
    pinned,
    enabled,
    busy,
    name,
    onrun,
  }: {
    commands: CommandView[];
    /** Ids of commands shown first for this app. */
    pinned: string[];
    /** Commands need selected text. */
    enabled: boolean;
    /** An answer is streaming or being pasted: shown, but nothing can run yet. */
    busy: boolean;
    name: (command: CommandView) => string;
    /** Runs the command at `index` of `commands` (the global order). */
    onrun: (index: number) => void;
  } = $props();

  const rows = $derived(pinnedFirst(commands, pinned));

  /** One row of chips: a vertical wheel scrolls it sideways. */
  function onwheel(event: WheelEvent) {
    const list = event.currentTarget as HTMLElement;
    if (event.deltaY !== 0 && event.deltaX === 0) list.scrollLeft += event.deltaY;
  }
</script>

<!-- Numbers follow the global command order (Alt+1..9; plain digits while focus is here),
     also for commands pinned to the top for this app, so a number always means the same
     command. Commands after the ninth are reached by click or Tab. -->
<section class="commands" aria-label={t("commands.label")} data-command-list>
  {#if !enabled}
    <p class="hint">{t("commands.needSelection")}</p>
  {/if}
  <ol {onwheel}>
    {#each rows as row (row.command.id)}
      <li>
        <button
          type="button"
          class:pinned={row.pinned}
          disabled={!enabled || busy}
          title={row.pinned ? t("commands.pinned") : undefined}
          onclick={() => onrun(row.index)}
        >
          {#if row.index < 9}<span class="key">{row.index + 1}</span>{/if}
          <CommandIcon emoji={row.command.emoji} icon={row.command.icon} />
          {name(row.command)}
        </button>
      </li>
    {/each}
  </ol>
</section>

<style>
  .commands {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
    background: var(--bar);
    border-bottom: 1px solid var(--border-soft);
  }

  .hint {
    margin: 0 4px;
    font-size: 11px;
    color: var(--fg-3);
  }

  ol {
    display: flex;
    gap: 4px;
    margin: 0;
    padding: 0;
    overflow-x: auto;
    list-style: none;
    scrollbar-width: none;
  }

  li {
    flex-shrink: 0;
  }

  button {
    display: flex;
    gap: 6px;
    align-items: center;
    padding: 5px 10px;
    font: inherit;
    font-size: 12px;
    font-weight: 500;
    color: var(--fg-2);
    white-space: nowrap;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 8px;
    transition:
      background 0.15s,
      color 0.15s,
      border-color 0.15s;
  }

  button:hover:not(:disabled) {
    color: var(--fg);
    background: var(--surface);
  }

  button:focus-visible {
    color: var(--fg);
    background: var(--surface);
    border-color: var(--accent-line);
    outline: none;
  }

  /* Pinned for this app: the demo's "active mode" look; same number as everywhere else. */
  button.pinned {
    color: var(--accent-text);
    background: var(--accent-soft);
    border-color: var(--accent-line);
  }

  button:disabled {
    opacity: 0.4;
  }

  .key {
    min-width: 14px;
    padding: 0 3px;
    font-size: 10px;
    font-weight: 600;
    color: var(--fg-3);
    text-align: center;
    background: var(--surface);
    border: 1px solid var(--border-soft);
    border-radius: 4px;
  }
</style>
