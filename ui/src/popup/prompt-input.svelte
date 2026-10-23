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

<!-- Enter / Shift+Enter are handled by the popup keymap (send vs. new line). The box grows
     with its text up to four lines, then scrolls. -->
<textarea
  bind:this={element}
  bind:value
  rows="1"
  {placeholder}
  {disabled}
  aria-label={t("prompt.label")}
  spellcheck="false"
></textarea>

<style>
  textarea {
    box-sizing: border-box;
    width: 100%;
    min-height: 1.45em;
    max-height: calc(4 * 1.45em);
    padding: 0;
    field-sizing: content;
    font: inherit;
    font-size: 16px;
    line-height: 1.45;
    color: var(--fg);
    resize: none;
    background: transparent;
    border: none;
    outline: none;
  }

  textarea::placeholder {
    color: var(--fg-3);
  }

  textarea:disabled {
    opacity: 0.5;
  }
</style>
