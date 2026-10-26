<script lang="ts">
  import { tick } from "svelte";
  import { recordHotkey } from "../lib/hotkey-from-event";
  import { t } from "../lib/i18n";
  import { type HotkeySlot, hotkeySet, refusalText } from "../lib/settings-client";

  // The main or screen-area hotkey: shown, recorded from a key press, or typed (for layouts
  // where AltGr or another app's hotkey keeps the press from reaching us). Rust checks and
  // registers it; the old hotkey keeps working until the new one is registered.

  let {
    slot = "main",
    hotkey,
    defaultHotkey,
    disabled,
    onchanged,
  }: {
    slot?: HotkeySlot;
    hotkey: string;
    defaultHotkey: string;
    disabled: boolean;
    /** The new hotkey as shown. */
    onchanged: (shown: string) => void;
  } = $props();

  let mode = $state<"show" | "record" | "type">("show");
  let typed = $state("");
  let error = $state("");
  let busy = $state(false);
  let recorder: HTMLButtonElement | undefined = $state();

  async function apply(text: string) {
    if (busy) return;
    busy = true;
    error = "";
    try {
      const shown = await hotkeySet(text, slot);
      mode = "show";
      onchanged(shown);
    } catch (e) {
      error = refusalText(e);
    } finally {
      busy = false;
    }
  }

  async function startRecording() {
    error = "";
    mode = "record";
    await tick();
    recorder?.focus();
  }

  function onRecordKey(event: KeyboardEvent) {
    // Plain Tab / Shift+Tab leave the recorder (keyboard users are never trapped).
    if (event.key === "Tab" && !event.ctrlKey && !event.altKey) {
      mode = "show";
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat || busy) return;
    const recorded = recordHotkey(event);
    switch (recorded.kind) {
      case "cancel":
        mode = "show";
        return;
      case "waiting":
        return;
      case "needsCtrlOrAlt":
        error = refusalText("hotkeyNeedsCtrlOrAlt");
        return;
      case "hotkey":
        void apply(recorded.text);
    }
  }

  function toggleTyping() {
    error = "";
    typed = hotkey;
    mode = mode === "type" ? "show" : "type";
  }
</script>

<div class="buttons">
  {#if mode === "record"}
    <button
      type="button"
      class="recording"
      bind:this={recorder}
      onkeydown={onRecordKey}
      onblur={() => {
        if (mode === "record" && !busy) mode = "show";
      }}
    >
      {t("general.hotkeyRecording")}
    </button>
  {:else}
    <kbd>{hotkey}</kbd>
    <button type="button" {disabled} onclick={startRecording}>{t("general.hotkeyRecord")}</button>
    <button type="button" {disabled} aria-expanded={mode === "type"} onclick={toggleTyping}>
      {t("general.hotkeyType")}
    </button>
    {#if hotkey !== defaultHotkey}
      <button type="button" {disabled} onclick={() => apply(defaultHotkey)}>
        {t("general.hotkeyDefault", { hotkey: defaultHotkey })}
      </button>
    {/if}
  {/if}
</div>
{#if mode === "type"}
  <form
    class="buttons"
    onsubmit={(event) => {
      event.preventDefault();
      void apply(typed);
    }}
  >
    <input
      bind:value={typed}
      spellcheck="false"
      autocomplete="off"
      aria-label={t(slot === "screen" ? "general.screenHotkey" : "general.hotkey")}
    />
    <button type="submit" class="primary" disabled={busy || disabled}>{t("general.hotkeyApply")}</button>
  </form>
  <p class="hint">{t("general.hotkeyTypeHint")}</p>
{/if}
{#if error}
  <p class="error" role="alert">{error}</p>
{/if}

<style>
  .recording {
    border-color: var(--accent) !important;
    outline: 2px solid var(--accent);
  }
</style>
