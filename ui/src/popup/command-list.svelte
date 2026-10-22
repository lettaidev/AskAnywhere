<script lang="ts">
  import { t } from "../lib/i18n";
  import type { CommandView } from "../lib/ipc";

  let {
    commands,
    enabled,
    name,
    onrun,
  }: {
    commands: CommandView[];
    /** Commands need selected text. */
    enabled: boolean;
    name: (command: CommandView) => string;
    onrun: (index: number) => void;
  } = $props();
</script>

<!-- Numbers follow the global command order (Alt+1..9; plain digits while focus is here);
     commands after the ninth are reached by click or Tab. -->
<section class="commands" aria-label={t("commands.label")} data-command-list>
  {#if !enabled}
    <p class="hint">{t("commands.needSelection")}</p>
  {/if}
  <ol>
    {#each commands as command, index (command.id)}
      <li>
        <button type="button" disabled={!enabled} onclick={() => onrun(index)}>
          <span class="key">{index < 9 ? index + 1 : ""}</span>
          <span aria-hidden="true">{command.emoji}</span>
          {name(command)}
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

  .key {
    min-width: 1.2em;
    font-size: 11px;
    text-align: center;
    border-radius: 3px;
    background: var(--surface);
  }
</style>
