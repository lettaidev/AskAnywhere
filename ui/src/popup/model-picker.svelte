<script lang="ts">
  import Icon from "../lib/icon.svelte";
  import { t } from "../lib/i18n";
  import type { ModelChoice, ModelPick } from "../lib/ipc";
  import { groupChoices, pickOf, pickValue } from "../lib/model-choices";

  // The header's model picker: Auto (the command's own model, else the default one) or one
  // model of one provider, for every request; the pick is remembered for the next popups. A
  // native select: the keyboard and screen readers work as usual, and its list opens outside
  // the small window.

  let {
    choices,
    defaultModel,
    pick = $bindable(),
    disabled,
    onpicked,
  }: {
    choices: ModelChoice[];
    /** What Auto uses for a typed prompt. */
    defaultModel: string;
    pick: ModelPick;
    /** An answer is streaming or being pasted. */
    disabled: boolean;
    /** A model was picked with the mouse: typing should go back to the prompt. */
    onpicked: () => void;
  } = $props();

  const groups = $derived(groupChoices(choices));
  // Arrow keys on the closed select change the pick too: focus stays then, so the user can
  // keep browsing. A mouse pick hands focus back (typed letters would pick models instead).
  let byPointer = false;
</script>

<label class="picker" title={t("popup.modelPickerHint")}>
  <span class="visually-hidden">{t("popup.model")}</span>
  <select
    bind:value={() => pickValue(choices, pick), (value) => (pick = pickOf(choices, value))}
    {disabled}
    onpointerdown={() => (byPointer = true)}
    onkeydown={() => (byPointer = false)}
    onchange={() => {
      if (byPointer) onpicked();
      byPointer = false;
    }}
  >
    <option value="">{t("popup.modelAuto", { model: defaultModel })}</option>
    {#each groups as group (group.providerId)}
      <optgroup label={group.name}>
        {#each group.items as item (item.index)}
          <option value={String(item.index)}>{item.model}</option>
        {/each}
      </optgroup>
    {/each}
  </select>
  <Icon name="chevronDown" size={12} />
</label>

<style>
  /* Looks like the model badge it replaces; the chevron says it opens. */
  .picker {
    position: relative;
    display: flex;
    align-items: center;
    color: var(--fg-2);
  }

  .picker :global(.icon) {
    position: absolute;
    right: 6px;
    pointer-events: none;
  }

  select {
    max-width: 180px;
    padding: 3px 22px 3px 8px;
    overflow: hidden;
    font: inherit;
    font-size: 11px;
    font-weight: 500;
    color: inherit;
    text-overflow: ellipsis;
    white-space: nowrap;
    appearance: none;
    cursor: pointer;
    background: var(--surface);
    border: 1px solid var(--border-soft);
    border-radius: 6px;
  }

  select:hover:not(:disabled) {
    color: var(--fg);
    border-color: var(--border);
  }

  select:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  select:disabled {
    cursor: default;
    opacity: 0.6;
  }

  /* The open list is drawn by the system: give it the card's colours. */
  option,
  optgroup {
    color: var(--fg);
    background: var(--card);
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
