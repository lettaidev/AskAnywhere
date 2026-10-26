<script lang="ts">
  import CommandIcon from "../lib/command-icon.svelte";
  import { language, t } from "../lib/i18n";
  import { refusalText } from "../lib/settings-client";
  import { commandName, type HistoryFull, type HistoryItem, historyCopy, historyDelete, historyEntry } from "./history-client";

  // One saved answer: when, where, which command, the question and the selection (or a
  // screen-area marker), and the answer. Previews first; "Show all" loads the full texts.
  // Copy puts the answer on the clipboard; Delete asks first.

  let { item, ondeleted }: { item: HistoryItem; ondeleted: () => void } = $props();

  let full = $state<HistoryFull | null>(null);
  let confirming = $state(false);
  let status = $state("");
  let error = $state("");

  const shown = $derived(full ?? item);
  const label = $derived(commandName(item.command) ?? t(item.command ? "history.customCommand" : "history.prompt"));
  const when = $derived(new Date(item.ts).toLocaleString(language === "vi" ? "vi-VN" : "en-US"));

  async function run(action: () => Promise<void>) {
    error = "";
    status = "";
    try {
      await action();
    } catch (e) {
      error = refusalText(e);
    }
  }

  const showAll = () => run(async () => void (full = await historyEntry(item.id)));
  const copy = () => run(async () => {
    await historyCopy(item.id);
    status = t("history.copied");
  });
  const remove = () => run(async () => {
    await historyDelete(item.id);
    ondeleted();
  });
</script>

<article class="entry group">
  <header>
    <span class="command">
      {#if item.command}<CommandIcon emoji={item.command.emoji} icon={item.command.icon} size={13} />{/if}
      {label}
    </span>
    <!-- Asked about a screen area: only this marker is saved, never the image. -->
    {#if item.screenArea}<span class="marker">{t("history.screenArea")}</span>{/if}
    <span class="hint">{item.app ? `${item.app} · ${when}` : when}</span>
  </header>
  {#if shown.prompt}<p class="question">{shown.prompt}</p>{/if}
  {#if shown.input}<blockquote class="hint">{shown.input}</blockquote>{/if}
  <p class="answer">{shown.output}</p>
  <div class="buttons">
    <button type="button" onclick={copy}>{t("history.copy")}</button>
    {#if !full}<button type="button" onclick={showAll}>{t("history.showAll")}</button>{/if}
    {#if confirming}
      <button type="button" class="danger" onclick={remove}>{t("history.deleteConfirm")}</button>
      <button type="button" onclick={() => (confirming = false)}>{t("form.cancel")}</button>
    {:else}
      <button type="button" onclick={() => (confirming = true)}>{t("history.delete")}</button>
    {/if}
    {#if status}<span class="ok" role="status">{status}</span>{/if}
  </div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</article>

<style>
  /* The card itself comes from the shared page style (a top-level group). */
  header {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 4px 12px;
  }

  .command {
    display: flex;
    gap: 6px;
    align-items: center;
    font-weight: 600;
    font-size: 13px;
  }

  .marker {
    margin-right: auto;
    padding: 1px 6px;
    font-size: 11px;
    color: var(--fg-3);
    background: var(--surface);
    border: 1px solid var(--border-soft);
    border-radius: 4px;
  }

  .question {
    font-weight: 500;
  }

  .question,
  .answer,
  blockquote {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .answer {
    line-height: 1.55;
  }

  blockquote {
    margin: 0;
    padding-left: 10px;
    border-left: 2px solid var(--accent-line);
  }
</style>
