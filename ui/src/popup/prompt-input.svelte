<script lang="ts">
  import { t } from "../lib/i18n";

  let {
    value = $bindable(""),
    element = $bindable(),
    placeholder,
    disabled,
  }: {
    value?: string;
    element?: HTMLTextAreaElement;
    placeholder: string;
    disabled: boolean;
  } = $props();
</script>

<!-- Enter / Shift+Enter are handled by the popup keymap (send vs. new line). -->
<textarea
  bind:this={element}
  bind:value
  rows="2"
  {placeholder}
  {disabled}
  aria-label={t("prompt.label")}
  spellcheck="false"
></textarea>

<style>
  textarea {
    box-sizing: border-box;
    width: 100%;
    resize: none;
    padding: 8px;
    font: inherit;
    color: inherit;
    background: transparent;
    border: 1px solid var(--border);
    border-radius: 6px;
    outline: none;
  }

  textarea:focus {
    border-color: var(--accent);
  }

  textarea:disabled {
    opacity: 0.5;
  }
</style>
