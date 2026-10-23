<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount, tick } from "svelte";
  import Icon, { type IconName } from "../lib/icon.svelte";
  import { t } from "../lib/i18n";
  import { providersList } from "../lib/settings-client";
  import { applyPrefs, type UiPrefs, uiPrefs } from "../lib/ui-prefs";
  import AboutTab from "./about-tab.svelte";
  import AdvancedTab from "./advanced-tab.svelte";
  import AiTab from "./ai-tab.svelte";
  import CommandsTab from "./commands-tab.svelte";
  import GeneralTab from "./general-tab.svelte";
  import PerAppTab from "./per-app-tab.svelte";
  import PrivacyTab from "./privacy-tab.svelte";

  // Settings window: General / AI / Commands / Apps / Privacy / Advanced / About tabs. Tabs
  // follow the ARIA tabs pattern (arrow keys, Home/End). A language change re-renders
  // everything. The tray's About opens `settings.html#about`, or switches an open window via
  // `settings:show-tab`.

  const TABS = [
    { id: "general", label: "tabs.general", icon: "sliders" },
    { id: "ai", label: "tabs.ai", icon: "cpu" },
    { id: "commands", label: "tabs.commands", icon: "zap" },
    { id: "apps", label: "tabs.perApp", icon: "appWindow" },
    { id: "privacy", label: "tabs.privacy", icon: "shield" },
    { id: "advanced", label: "tabs.advanced", icon: "wrench" },
    { id: "about", label: "tabs.about", icon: "info" },
  ] as const satisfies readonly { id: string; label: string; icon: IconName }[];
  type Tab = (typeof TABS)[number]["id"];

  function tabFrom(value: string): Tab | null {
    return TABS.find((item) => item.id === value)?.id ?? null;
  }

  const requested = tabFrom(location.hash.slice(1));
  let tab = $state<Tab>(requested ?? "general");
  /** Bumped after a language change so every string is rendered again. */
  let rendered = $state(0);

  function prefsChanged(prefs: UiPrefs) {
    applyPrefs(prefs);
    rendered += 1;
  }

  async function onTabKey(event: KeyboardEvent) {
    const index = TABS.findIndex((item) => item.id === tab);
    const next =
      event.key === "ArrowDown" || event.key === "ArrowRight"
        ? (index + 1) % TABS.length
        : event.key === "ArrowUp" || event.key === "ArrowLeft"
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
    if (!requested) {
      providersList().then(
        (view) => {
          if (view.providers.length === 0) tab = "ai";
        },
        (e: unknown) => console.error("providers_list failed", e),
      );
    }
    const unlisten = listen<string>("settings:show-tab", (event) => {
      tab = tabFrom(event.payload) ?? tab;
    });
    return () => void unlisten.then((stop) => stop());
  });
</script>

{#key rendered}
  <div class="shell">
    <nav class="sidebar">
      <div class="brand">
        <span class="mark" aria-hidden="true"><Icon name="sparkles" size={14} /></span>
        AskAnywhere
      </div>
      <div
        class="tabs"
        role="tablist"
        aria-label={t("tabs.label")}
        aria-orientation="vertical"
        tabindex="-1"
        onkeydown={onTabKey}
      >
        {#each TABS as item (item.id)}
          <button
            type="button"
            role="tab"
            id="tab-{item.id}"
            aria-selected={tab === item.id}
            aria-controls="tab-panel"
            tabindex={tab === item.id ? 0 : -1}
            title={t(item.label)}
            onclick={() => (tab = item.id)}
          >
            <Icon name={item.icon} size={16} />
            <span class="label">{t(item.label)}</span>
          </button>
        {/each}
      </div>
    </nav>
    <main>
      <h1>{t(TABS.find((item) => item.id === tab)?.label ?? "tabs.general")}</h1>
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
        {:else if tab === "advanced"}
          <AdvancedTab />
        {:else}
          <AboutTab />
        {/if}
      </div>
    </main>
  </div>
{/key}

<style>
  /* Sidebar of sections (Windows 11 settings style) and the page; below 560 px the
     sidebar keeps only its icons. */
  .shell {
    display: flex;
    min-height: 100vh;
  }

  .sidebar {
    position: sticky;
    top: 0;
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    gap: 12px;
    box-sizing: border-box;
    width: 180px;
    height: 100vh;
    padding: 16px 10px;
    background: var(--card-2);
    border-right: 1px solid var(--border-soft);
  }

  .brand {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 0 8px 4px;
    font-size: 13px;
    font-weight: 600;
  }

  .mark {
    display: flex;
    padding: 5px;
    color: var(--on-accent);
    background: var(--avatar);
    border-radius: 7px;
  }

  .tabs {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .tabs button {
    position: relative;
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 7px 10px;
    font: inherit;
    font-size: 13px;
    color: var(--fg-2);
    text-align: left;
    background: transparent;
    border: none;
    border-radius: 8px;
    transition:
      background 0.15s,
      color 0.15s;
  }

  .tabs button:hover {
    color: var(--fg);
    background: var(--surface);
  }

  .tabs button[aria-selected="true"] {
    color: var(--fg);
    background: var(--surface-hover);
  }

  /* The selected section's accent bar, as in Windows 11 navigation. */
  .tabs button[aria-selected="true"]::before {
    position: absolute;
    top: 9px;
    bottom: 9px;
    left: 0;
    width: 3px;
    content: "";
    background: var(--accent);
    border-radius: 2px;
  }

  .tabs button[aria-selected="true"] :global(.icon) {
    color: var(--accent);
  }

  .tabs button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }

  main {
    flex: 1;
    min-width: 0;
    max-width: 720px;
    padding: 20px 24px 28px;
  }

  h1 {
    margin: 0 0 16px;
    font-size: 20px;
    font-weight: 600;
  }

  @media (width < 560px) {
    .sidebar {
      width: 56px;
    }

    .brand {
      justify-content: center;
      padding: 0 0 4px;
      font-size: 0;
    }

    .tabs button {
      justify-content: center;
    }

    .label {
      display: none;
    }
  }
</style>
