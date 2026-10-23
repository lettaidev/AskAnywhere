<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import { type AppInfo, appInfo, refusalText, settingSet, updateCheck, updateInstall } from "../lib/settings-client";
  import ThirdPartyNotices from "./third-party-notices.svelte";

  // About: version, updates, license and what leaves this PC. Installing an update closes the
  // app (the installer starts the new version), so success never comes back here.

  let info = $state<AppInfo | null>(null);
  let error = $state("");
  let checking = $state(false);
  let installing = $state(false);
  let upToDate = $state(false);

  async function load() {
    info = await appInfo();
  }

  async function setAutoCheck(on: boolean) {
    error = "";
    try {
      await settingSet({ kind: "updateCheck", value: on });
    } catch (e) {
      error = refusalText(e);
    }
    await load().catch((e: unknown) => (error = refusalText(e)));
  }

  async function checkNow() {
    error = "";
    upToDate = false;
    checking = true;
    try {
      const version = await updateCheck();
      upToDate = version === null;
      await load();
    } catch (e) {
      error = refusalText(e);
    } finally {
      checking = false;
    }
  }

  async function install() {
    error = "";
    installing = true;
    try {
      await updateInstall();
    } catch (e) {
      error = refusalText(e);
    } finally {
      installing = false;
    }
  }

  onMount(() => {
    load().catch((e: unknown) => (error = refusalText(e)));
  });
</script>

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}
<section class="group">
  <h2>AskAnywhere</h2>
  {#if info}<p>{t("about.version", { version: info.version })}</p>{/if}
  <p>{t("about.tagline")}</p>
</section>
{#if info}
  <section class="group">
    <h2>{t("about.updatesTitle")}</h2>
    <label class="inline">
      <input type="checkbox" checked={info.updateCheck} onchange={(e) => setAutoCheck(e.currentTarget.checked)} />
      {t("about.updateAuto")}
    </label>
    <p class="hint">{t("about.updateHint")}</p>
    <div class="buttons">
      {#if info.updateVersion}
        <button type="button" class="primary" disabled={installing} onclick={install}>
          {t(installing ? "about.updateInstalling" : "about.updateInstall", { version: info.updateVersion })}
        </button>
      {:else}
        <button type="button" disabled={checking} onclick={checkNow}>
          {t(checking ? "about.updateChecking" : "about.updateCheck")}
        </button>
        {#if upToDate}<span class="hint" role="status">{t("about.updateNone")}</span>{/if}
      {/if}
    </div>
  </section>
{/if}
<section class="group">
  <h2>{t("about.privacyTitle")}</h2>
  <p class="hint">{t("about.privacy")}</p>
</section>
<section class="group">
  <p class="hint">{t("about.license")}</p>
</section>
<ThirdPartyNotices />
