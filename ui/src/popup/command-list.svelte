<script lang="ts">
  import { t } from "../lib/i18n";
  import type { CommandView } from "../lib/ipc";

  import { pinnedFirst } from "../lib/command-order";

  let {
    commands,
    pinned,
    enabled,
    name,
    onrun,
  }: {
    commands: CommandView[];
    /** Ids of commands shown first for this app. */
    pinned: string[];
    /** Commands need selected text. */
    enabled: boolean;
    name: (command: CommandView) => string;
    /** Runs the command at `index` of `commands` (the global order). */
    onrun: (index: number) => void;
  } = $props();

  const rows = $derived(pinnedFirst(commands, pinned));
</script>

<!-- Numbers follow the global command order (Alt+1..9; plain digits while focus is here),
     also for commands pinned to the top for this app, so a number always means the same
     command. Commands after the ninth are reached by click or Tab. -->
<section class="commands" aria-label={t("commands.label")} data-command-list>
  {#if !enabled}
    <p class="hint">{t("commands.needSelection")}</p>
  {/if}
  <ol>
    {#each rows as row (row.command.id)}
      <li class:pinned={row.pinned}>
        <button
          type="button"
          disabled={!enabled}
          title={row.pinned ? t("commands.pinned") : undefined}
          onclick={() => onrun(row.index)}
        >
          <span class="key">{row.index < 9 ? row.index + 1 : ""}</span>
          <span aria-hidden="true">{row.command.emoji}</span>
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
    gap: 4px;
  }

  .hint {
    margin: 0;
    font-size: 12px;
    opacity: 0.7;
  }

  ol {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 2px 6px;
    /* About five rows (ten commands); more scroll, so the prompt and answer stay in view. */
    max-height: 9.5em;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  button {
    display: flex;
    gap: 6px;
    align-items: center;
    width: 100%;
    padding: 3px 6px;
    font: inherit;
    font-size: 13px;
    color: inherit;
    text-align: left;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 4px;
  }

  button:hover:not(:disabled),
  button:focus-visible {
    background: var(--surface);
    border-color: var(--accent);
    outline: none;
  }

  button:disabled {
    opacity: 0.4;
  }

  /* Pinned for this app: marked, same number as everywhere else. */
  .pinned button {
    border-left: 2px solid var(--accent);
  }

  .key {
    min-width: 1.2em;
    font-size: 11px;
    text-align: center;
    border-radius: 3px;
    background: var(--surface);
  }
</style>
