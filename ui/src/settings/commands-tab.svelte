<script lang="ts">
  import { onMount, tick } from "svelte";
  import CommandIcon from "../lib/command-icon.svelte";
  import { altNumbers, moveId } from "../lib/command-order";
  import { language, t } from "../lib/i18n";
  import {
    type CommandSettingsView,
    commandDelete,
    commandSetEnabled,
    commandsList,
    commandsReorder,
    commandsRestore,
    type CommandsView,
    type ProviderView,
    providersList,
    refusalText,
  } from "../lib/settings-client";
  import CommandEditor from "./command-editor.svelte";

  // Commands tab: the popup's list in its order. Turn on/off, edit, delete (custom only),
  // move with Alt+↑/↓ (focus anywhere in the row), the arrow buttons, or drag and drop.

  let view = $state<CommandsView | null>(null);
  let providers = $state<ProviderView[]>([]);
  let editing = $state<CommandSettingsView | "new" | null>(null);
  /** Pending confirmation: `delete:<id>`, `restore` or `resetAll`. */
  let confirming = $state<string | null>(null);
  let error = $state("");
  let dragFrom: number | null = null;

  const numbers = $derived(view ? altNumbers(view.commands) : []);

  async function load() {
    const [commands, providerList] = await Promise.all([commandsList(), providersList()]);
    view = commands;
    providers = providerList.providers;
  }

  function change(action: Promise<unknown>) {
    error = "";
    confirming = null;
    action.then(load).catch((e: unknown) => {
      error = refusalText(e);
      void load().catch(() => {});
    });
  }

  function name(command: CommandSettingsView): string {
    return command.name ?? (language === "vi" ? command.nameVi : command.nameEn);
  }

  /** Moves the command at `from` to `to`; focus stays on the control that had it. */
  async function move(from: number, to: number) {
    if (!view || view.readOnly) return;
    const ids = view.commands.map((c) => c.id);
    const next = moveId(ids, from, to);
    if (next === ids) return;
    const focused = document.activeElement;
    const byId = new Map(view.commands.map((c) => [c.id, c]));
    view.commands = next.map((id) => byId.get(id)).filter((c) => c !== undefined);
    change(commandsReorder(next));
    await tick();
    if (focused instanceof HTMLElement) focused.focus();
  }

  function onRowKey(event: KeyboardEvent, index: number) {
    if (!event.altKey || (event.key !== "ArrowUp" && event.key !== "ArrowDown")) return;
    event.preventDefault();
    void move(index, index + (event.key === "ArrowUp" ? -1 : 1));
  }

  onMount(() => {
    load().catch((e: unknown) => (error = refusalText(e)));
  });
</script>

{#if editing}
  <CommandEditor
    initial={editing === "new" ? null : editing}
    {providers}
    readOnly={!!view?.readOnly}
    onsaved={() => {
      editing = null;
      load().catch((e: unknown) => (error = refusalText(e)));
    }}
    oncancel={() => (editing = null)}
  />
{:else}
  <p class="hint">{t("commands.settingsHint")}</p>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  {#if view}
    <ol class="rows">
      {#each view.commands as command, index (command.id)}
        <!-- Keyboard reordering is Alt+↑/↓ on the row's controls (and the arrow buttons);
             dragging is the pointer shortcut for the same thing. -->
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <li
          class:off={!command.enabled}
          draggable={!view.readOnly}
          ondragstart={() => (dragFrom = index)}
          ondragover={(e) => e.preventDefault()}
          ondrop={(e) => {
            e.preventDefault();
            if (dragFrom !== null) void move(dragFrom, index);
            dragFrom = null;
          }}
          onkeydown={(e) => onRowKey(e, index)}
        >
          <span class="number">{numbers[index] ?? ""}</span>
          <span class="mark"><CommandIcon emoji={command.emoji} icon={command.icon} /></span>
          <span class="name">
            {name(command)}
            {#if !command.builtin}<span class="badge">{t("commands.custom")}</span>{/if}
            {#if command.hotkey}
              <kbd
                class:inactive={command.enabled && !command.hotkeyActive}
                title={command.enabled && !command.hotkeyActive
                  ? t(view.paused ? "general.hotkeyPaused" : "commands.hotkeyInactive", { hotkey: command.hotkey })
                  : undefined}>{command.hotkey}</kbd
              >
            {/if}
          </span>
          <label class="inline">
            <input
              type="checkbox"
              checked={command.enabled}
              disabled={view.readOnly}
              onchange={(e) => change(commandSetEnabled(command.id, e.currentTarget.checked))}
            />
            {t("commands.on")}
          </label>
          <button
            type="button"
            class="arrow"
            aria-label={t("commands.moveUp")}
            disabled={view.readOnly || index === 0}
            onclick={() => move(index, index - 1)}>↑</button
          >
          <button
            type="button"
            class="arrow"
            aria-label={t("commands.moveDown")}
            disabled={view.readOnly || index === view.commands.length - 1}
            onclick={() => move(index, index + 1)}>↓</button
          >
          <button type="button" onclick={() => (editing = command)}>{t("commands.edit")}</button>
          {#if !command.builtin}
            {#if confirming === `delete:${command.id}`}
              <button type="button" class="danger" onclick={() => change(commandDelete(command.id))}>
                {t("commands.deleteConfirm")}
              </button>
              <button type="button" onclick={() => (confirming = null)}>{t("form.cancel")}</button>
            {:else}
              <button type="button" disabled={view.readOnly} onclick={() => (confirming = `delete:${command.id}`)}>
                {t("commands.delete")}
              </button>
            {/if}
          {/if}
        </li>
      {/each}
    </ol>
    <div class="buttons">
      <button type="button" class="primary" disabled={view.readOnly} onclick={() => (editing = "new")}>
        {t("commands.add")}
      </button>
      {#if confirming === "restore"}
        <button type="button" class="danger" onclick={() => change(commandsRestore(false))}>
          {t("commands.restoreConfirm")}
        </button>
        <button type="button" onclick={() => (confirming = null)}>{t("form.cancel")}</button>
      {:else if confirming === "resetAll"}
        <button type="button" class="danger" onclick={() => change(commandsRestore(true))}>
          {t("commands.resetAllConfirm")}
        </button>
        <button type="button" onclick={() => (confirming = null)}>{t("form.cancel")}</button>
      {:else}
        <button type="button" disabled={view.readOnly} onclick={() => (confirming = "restore")}>
          {t("commands.restore")}
        </button>
        <button type="button" disabled={view.readOnly} onclick={() => (confirming = "resetAll")}>
          {t("commands.resetAll")}
        </button>
      {/if}
    </div>
  {/if}
{/if}

<style>
  .rows {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
    padding: 6px 10px;
    background: var(--card);
    border: 1px solid var(--border-soft);
    border-radius: 8px;
    cursor: grab;
  }

  li:hover {
    border-color: var(--border);
  }

  li.off .name,
  li.off .mark {
    opacity: 0.5;
  }

  /* Same width with an icon, an emoji or nothing (custom command), so names line up. */
  .mark {
    display: flex;
    justify-content: center;
    min-width: 18px;
    color: var(--accent-text);
  }

  .number {
    min-width: 1.2em;
    font-size: 11px;
    text-align: center;
    opacity: 0.75;
  }

  .name {
    flex: 1;
    min-width: 140px;
    font-size: 13px;
  }

  .badge {
    margin-left: 4px;
    padding: 0 6px;
    font-size: 11px;
    border: 1px solid var(--border);
    border-radius: 8px;
  }

  .name kbd {
    margin-left: 4px;
    font-size: 11px;
  }

  /* Hotkey owned by another app. */
  .name kbd.inactive {
    color: var(--warn);
    border-color: var(--warn);
    text-decoration: line-through;
  }

  .arrow {
    padding: 2px 8px !important;
  }
</style>
