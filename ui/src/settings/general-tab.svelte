<script lang="ts">
  import { onMount } from "svelte";
  import { type LanguagePref, t } from "../lib/i18n";
  import {
    type GeneralView,
    refusalText,
    type SettingChange,
    settingSet,
    settingsGeneral,
  } from "../lib/settings-client";
  import type { ThemePref, UiPrefs } from "../lib/ui-prefs";
  import HotkeyRecorder from "./hotkey-recorder.svelte";

  // General tab: hotkey, interface language, theme, startup, close on click outside.
  // Each control saves on change; language and theme then apply to both windows.

  let { onprefs }: { onprefs: (prefs: UiPrefs) => void } = $props();

  let view = $state<GeneralView | null>(null);
  let error = $state("");
  let notice = $state("");

  async function load() {
    view = await settingsGeneral();
  }

  async function set(change: SettingChange) {
    error = "";
    notice = "";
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

  function hotkeyChanged(shown: string) {
    notice = t("general.hotkeySaved", { hotkey: shown });
    load().catch((e: unknown) => (error = refusalText(e)));
  }

  onMount(() => {
    load().catch((e: unknown) => (error = refusalText(e)));
  });
</script>

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}
{#if view}
  {#if view.readOnly}
    <p class="error" role="alert">{t("settings.error.readOnly")}</p>
  {/if}
  <section class="group">
    <h2>{t("general.hotkey")}</h2>
    <p class="hint">{t("general.hotkeyHint")}</p>
    <HotkeyRecorder
      hotkey={view.hotkey}
      defaultHotkey={view.hotkeyDefault}
      disabled={view.readOnly}
      onchanged={hotkeyChanged}
    />
    {#if notice}
      <p class="ok" role="status">{notice}</p>
    {:else if view.paused}
      <p class="hint" role="status">{t("general.hotkeyPaused")}</p>
    {:else if !view.hotkeyActive}
      <p class="error" role="alert">{t("general.hotkeyInactive")}</p>
    {/if}
  </section>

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
