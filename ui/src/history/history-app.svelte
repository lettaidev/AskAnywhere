<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import { refusalText } from "../lib/settings-client";
  import { applyPrefs, uiPrefs } from "../lib/ui-prefs";
  import { type HistoryList, historyClear, historyList } from "./history-client";
  import HistoryEntry from "./history-entry.svelte";

  // History window: saved answers, newest first, with search. Reloads when a new answer is
  // saved or the history is cleared (`history:changed`). Says so when history is off.

  let list = $state<HistoryList | null>(null);
  let query = $state("");
  let error = $state("");
  let confirmingClear = $state(false);
  let rendered = $state(0);
  let timer: ReturnType<typeof setTimeout> | undefined;

  async function load() {
    try {
      list = await historyList(query);
      error = "";
    } catch (e) {
      error = refusalText(e);
    }
  }

  function search() {
    clearTimeout(timer);
    timer = setTimeout(load, 200);
  }

  async function clearAll() {
    confirmingClear = false;
    try {
      await historyClear();
    } catch (e) {
      error = refusalText(e);
    }
    await load();
  }

  onMount(() => {
    uiPrefs().then(
      (prefs) => {
        applyPrefs(prefs);
        rendered += 1;
      },
      (e: unknown) => console.error("ui_prefs failed", e),
    );
    void load();
    const unlisten = listen("history:changed", () => void load());
    return () => {
      clearTimeout(timer);
      void unlisten.then((stop) => stop());
    };
  });
</script>

{#key rendered}
  <main class="tab-page">
    <h2>{t("history.title")}</h2>
    {#if list && !list.enabled}
      <p class="hint" role="status">{t("history.off")}</p>
    {/if}
    <div class="toolbar">
      <input
        type="search"
        placeholder={t("history.search")}
        aria-label={t("history.search")}
        bind:value={query}
        oninput={search}
      />
      {#if confirmingClear}
        <button type="button" class="danger" onclick={clearAll}>{t("history.clearConfirm")}</button>
        <button type="button" onclick={() => (confirmingClear = false)}>{t("form.cancel")}</button>
      {:else}
        <button type="button" disabled={!list?.items.length && !query} onclick={() => (confirmingClear = true)}>
          {t("history.clear")}
        </button>
      {/if}
    </div>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    {#if list}
      {#if list.items.length === 0}
        <p class="hint">{t(query.trim() ? "history.noMatch" : "history.empty")}</p>
      {:else}
        {#each list.items as item (item.id)}
          <HistoryEntry {item} ondeleted={load} />
        {/each}
      {/if}
    {/if}
  </main>
{/key}

<style>
  main {
    padding: 16px 20px;
  }

  .toolbar {
    display: flex;
    gap: 8px;
  }

  .toolbar input {
    flex: 1;
  }
</style>
