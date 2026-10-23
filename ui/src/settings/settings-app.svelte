<script lang="ts">
  import { onMount, tick } from "svelte";
  import { t } from "../lib/i18n";
  import { providersList } from "../lib/settings-client";
  import { applyPrefs, type UiPrefs, uiPrefs } from "../lib/ui-prefs";
  import AdvancedTab from "./advanced-tab.svelte";
  import AiTab from "./ai-tab.svelte";
  import CommandsTab from "./commands-tab.svelte";
  import GeneralTab from "./general-tab.svelte";
  import PerAppTab from "./per-app-tab.svelte";
  import PrivacyTab from "./privacy-tab.svelte";

  // Settings window: General / AI / Commands / Apps / Privacy / Advanced tabs. Tabs follow
  // the ARIA tabs pattern (arrow keys, Home/End). A language change re-renders everything.

  const TABS = [
    { id: "general", label: "tabs.general" },
    { id: "ai", label: "tabs.ai" },
    { id: "commands", label: "tabs.commands" },
    { id: "apps", label: "tabs.perApp" },
    { id: "privacy", label: "tabs.privacy" },
    { id: "advanced", label: "tabs.advanced" },
  ] as const;
  type Tab = (typeof TABS)[number]["id"];

  let tab = $state<Tab>("general");
  /** Bumped after a language change so every string is rendered again. */
  let rendered = $state(0);

  function prefsChanged(prefs: UiPrefs) {
    applyPrefs(prefs);
    rendered += 1;
  }

  async function onTabKey(event: KeyboardEvent) {
    const index = TABS.findIndex((item) => item.id === tab);
    const next =
      event.key === "ArrowRight"
        ? (index + 1) % TABS.length
        : event.key === "ArrowLeft"
          ? (index + TABS.length - 1) % TABS.length
          : event.key === "Home"
            ? 0
            : event.key === "End"
              ? TABS.length - 1
              : -1;
    const target = TABS[next];
    if (!target) return;
    event.preventDefault();
    tab = target.id;
    await tick();
    document.getElementById(`tab-${tab}`)?.focus();
  }

  onMount(() => {
    uiPrefs().then(prefsChanged, (e: unknown) => console.error("ui_prefs failed", e));
    // Opened to set up a first provider: start on the AI tab.
    providersList().then(
      (view) => {
        if (view.providers.length === 0) tab = "ai";
      },
      (e: unknown) => console.error("providers_list failed", e),
    );
  });
</script>

{#key rendered}
  <div class="shell">
    <div class="tabs" role="tablist" aria-label={t("tabs.label")} tabindex="-1" onkeydown={onTabKey}>
      {#each TABS as item (item.id)}
        <button
          type="button"
          role="tab"
          id="tab-{item.id}"
          aria-selected={tab === item.id}
          aria-controls="tab-panel"
          tabindex={tab === item.id ? 0 : -1}
          onclick={() => (tab = item.id)}
        >
          {t(item.label)}
        </button>
      {/each}
    </div>
    <main>
      <div id="tab-panel" class="tab-page" role="tabpanel" aria-labelledby="tab-{tab}">
        {#if tab === "general"}
          <GeneralTab onprefs={prefsChanged} />
        {:else if tab === "ai"}
          <AiTab />
        {:else if tab === "commands"}
          <CommandsTab />
        {:else if tab === "apps"}
          <PerAppTab />
        {:else if tab === "privacy"}
          <PrivacyTab />
        {:else}
          <AdvancedTab />
        {/if}
      </div>
    </main>
  </div>
{/key}

<style>
  .shell {
    display: flex;
    flex-direction: column;
    max-width: 680px;
  }

  .tabs {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    gap: 2px;
    padding: 8px 20px 0;
    background: var(--bg);
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    padding: 6px 14px;
    font: inherit;
    font-size: 13px;
    color: inherit;
    background: transparent;
    border: none;
    border-bottom: 2px solid transparent;
    opacity: 0.75;
  }

  .tabs button[aria-selected="true"] {
    border-bottom-color: var(--accent);
    opacity: 1;
  }

  .tabs button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }

  main {
    padding: 16px 20px;
  }
</style>
