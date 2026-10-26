<script lang="ts">
  import { onMount } from "svelte";
  import { type LanguagePref, t } from "../lib/i18n";
  import {
    type GeneralView,
    type HotkeySlot,
    refusalText,
    type SettingChange,
    settingSet,
    settingsGeneral,
  } from "../lib/settings-client";
  import type { ThemePref, UiPrefs } from "../lib/ui-prefs";
  import HotkeyRecorder from "./hotkey-recorder.svelte";

  // General tab: hotkeys (main, screen area), interface language, theme, startup, close on
  // click outside.
  // Each control saves on change; language and theme then apply to both windows.

  let { onprefs }: { onprefs: (prefs: UiPrefs) => void } = $props();

  let view = $state<GeneralView | null>(null);
  let error = $state("");
  /** Saved-hotkey message, shown under the hotkey it is about. */
  let notice = $state<{ slot: HotkeySlot; text: string } | null>(null);

  /** Each hotkey's texts. */
  const TEXT = {
    main: {
      title: "general.hotkey",
      hint: "general.hotkeyHint",
      saved: "general.hotkeySaved",
      inactive: "general.hotkeyInactive",
    },
    screen: {
      title: "general.screenHotkey",
      hint: "general.screenHotkeyHint",
      saved: "general.screenHotkeySaved",
      inactive: "general.screenHotkeyInactive",
    },
  } as const;

  async function load() {
    view = await settingsGeneral();
  }

  async function set(change: SettingChange) {
    error = "";
    notice = null;
    try {
      await settingSet(change);
      await load();
      if (view && (change.kind === "language" || change.kind === "theme")) {
        onprefs({ language: view.language, theme: view.theme });
      }
    } catch (e) {
      error = refusalText(e);
      await load().catch(() => {});
    }
  }

  function hotkeyChanged(slot: HotkeySlot, shown: string) {
    notice = { slot, text: t(TEXT[slot].saved, { hotkey: shown }) };
    load().catch((e: unknown) => (error = refusalText(e)));
  }

  onMount(() => {
    load().catch((e: unknown) => (error = refusalText(e)));
  });
</script>

{#snippet hotkeyGroup(
  slot: HotkeySlot,
  hotkey: string,
  defaultHotkey: string,
  active: boolean,
  readOnly: boolean,
)}
  <section class="group" aria-labelledby="hotkey-{slot}">
    <h2 id="hotkey-{slot}">{t(TEXT[slot].title)}</h2>
    <p class="hint">{t(TEXT[slot].hint)}</p>
    <HotkeyRecorder
      {slot}
      {hotkey}
      {defaultHotkey}
      disabled={readOnly}
      onchanged={(shown) => hotkeyChanged(slot, shown)}
    />
    {#if notice?.slot === slot}
      <p class="ok" role="status">{notice.text}</p>
    {:else if !active && !view?.paused}
      <p class="error" role="alert">{t(TEXT[slot].inactive)}</p>
    {/if}
  </section>
{/snippet}

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}
{#if view}
  {#if view.readOnly}
    <p class="error" role="alert">{t("settings.error.readOnly")}</p>
  {/if}
  {#if view.paused}
    <p class="hint" role="status">{t("general.hotkeyPaused")}</p>
  {/if}
  {@render hotkeyGroup("main", view.hotkey, view.hotkeyDefault, view.hotkeyActive, view.readOnly)}
  {@render hotkeyGroup(
    "screen",
    view.screenHotkey,
    view.screenHotkeyDefault,
    view.screenHotkeyActive,
    view.readOnly,
  )}

  <label class="field">
    {t("general.language")}
    <select
      value={view.language}
      disabled={view.readOnly}
      onchange={(e) => set({ kind: "language", value: e.currentTarget.value as LanguagePref })}
    >
      <option value="system">{t("general.languageSystem")}</option>
      <option value="vi">Tiếng Việt</option>
      <option value="en">English</option>
    </select>
  </label>

  <label class="field">
    {t("general.theme")}
    <select
      value={view.theme}
      disabled={view.readOnly}
      onchange={(e) => set({ kind: "theme", value: e.currentTarget.value as ThemePref })}
    >
      <option value="system">{t("general.themeSystem")}</option>
      <option value="light">{t("general.themeLight")}</option>
      <option value="dark">{t("general.themeDark")}</option>
    </select>
  </label>

  {#if view.launchAtStartup !== null}
    <label class="inline">
      <input
        type="checkbox"
        checked={view.launchAtStartup}
        onchange={(e) => set({ kind: "launchAtStartup", value: e.currentTarget.checked })}
      />
      {t("general.startup")}
    </label>
  {/if}

  <label class="inline">
    <input
      type="checkbox"
      checked={view.closeOnBlur}
      disabled={view.readOnly}
      onchange={(e) => set({ kind: "closeOnBlur", value: e.currentTarget.checked })}
    />
    {t("general.closeOnBlur")}
  </label>
{/if}
