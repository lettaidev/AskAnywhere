<script lang="ts">
  import { tick } from "svelte";
  import { recordHotkey } from "../lib/hotkey-from-event";
  import { t } from "../lib/i18n";
  import { refusalText } from "../lib/settings-client";

  // A command's own hotkey: recorded from a key press or typed. Saved with the command; Rust
  // checks it then (Ctrl or Alt, not reserved, not used by AskAnywhere or another app).

  let { value = $bindable() }: { value: string } = $props();

  let recording = $state(false);
  let error = $state("");
  let recorder: HTMLButtonElement | undefined = $state();

  async function startRecording() {
    error = "";
    recording = true;
    await tick();
    recorder?.focus();
  }

  function onRecordKey(event: KeyboardEvent) {
    // Plain Tab / Shift+Tab leave the recorder (keyboard users are never trapped).
    if (event.key === "Tab" && !event.ctrlKey && !event.altKey) {
      recording = false;
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    if (event.repeat) return;
    const recorded = recordHotkey(event);
    switch (recorded.kind) {
      case "cancel":
        recording = false;
        return;
      case "waiting":
        return;
      case "needsCtrlOrAlt":
        error = refusalText("hotkeyNeedsCtrlOrAlt");
        return;
      case "hotkey":
        value = recorded.text;
        recording = false;
    }
  }
</script>

<div class="field">
  <span id="command-hotkey-label">{t("command.hotkey")}</span>
  <div class="buttons">
    {#if recording}
      <button
        type="button"
        class="recording"
        bind:this={recorder}
        onkeydown={onRecordKey}
        onblur={() => (recording = false)}
      >
        {t("command.hotkeyRecording")}
      </button>
    {:else}
      <input
        bind:value
        spellcheck="false"
        autocomplete="off"
        maxlength="40"
        placeholder="Ctrl+Alt+T"
        aria-labelledby="command-hotkey-label"
      />
      <button type="button" onclick={startRecording}>{t("command.hotkeyRecord")}</button>
      {#if value}
        <button type="button" onclick={() => (value = "")}>{t("command.hotkeyClear")}</button>
      {/if}
    {/if}
  </div>
</div>
<p class="hint">{t("command.hotkeyHint")}</p>
{#if error}
  <p class="error" role="alert">{error}</p>
{/if}

<style>
  .recording {
    border-color: var(--accent) !important;
    outline: 2px solid var(--accent);
  }
</style>
