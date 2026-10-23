<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import { appInfo, refusalText } from "../lib/settings-client";

  // About: version, license and what leaves this PC.

  let version = $state("");
  let error = $state("");

  onMount(() => {
    appInfo().then(
      (info) => (version = info.version),
      (e: unknown) => (error = refusalText(e)),
    );
  });
</script>

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}
<section class="group">
  <h2>AskAnywhere</h2>
  {#if version}<p>{t("about.version", { version })}</p>{/if}
  <p>{t("about.tagline")}</p>
</section>
<section class="group">
  <h2>{t("about.privacyTitle")}</h2>
  <p class="hint">{t("about.privacy")}</p>
</section>
<section class="group">
  <p class="hint">{t("about.license")}</p>
</section>
