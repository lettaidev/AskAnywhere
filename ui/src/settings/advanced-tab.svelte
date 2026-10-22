<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import {
    refusalText,
    settingSet,
    settingsExport,
    settingsGeneral,
    settingsImport,
  } from "../lib/settings-client";

  // Advanced tab: selection length limit, export and import. Exports never hold API keys;
  // imported providers come without keys (Rust gives them new ids).

  let maxInputChars = $state(20000);
  let range = $state<[number, number]>([1000, 100000]);
  let readOnly = $state(false);
  let limitStatus = $state<{ ok: boolean; text: string } | null>(null);
  let fileStatus = $state<{ ok: boolean; lines: string[] } | null>(null);
  let busy = $state(false);

  async function load() {
    const view = await settingsGeneral();
    maxInputChars = view.maxInputChars;
    range = view.maxInputRange;
    readOnly = view.readOnly;
  }

  async function saveLimit(event: SubmitEvent) {
    event.preventDefault();
    limitStatus = null;
    try {
      await settingSet({ kind: "maxInputChars", value: Math.round(Number(maxInputChars)) });
      limitStatus = { ok: true, text: t("advanced.saved") };
    } catch (e) {
      limitStatus = { ok: false, text: refusalText(e) };
    }
  }

  async function run(action: () => Promise<string[] | null>) {
    if (busy) return;
    busy = true;
    fileStatus = null;
    try {
      const lines = await action();
      if (lines) fileStatus = { ok: true, lines };
    } catch (e) {
      fileStatus = { ok: false, lines: [refusalText(e)] };
    } finally {
      busy = false;
    }
  }

  const exportFile = () =>
    run(async () => ((await settingsExport()) ? [t("advanced.exported")] : null));

  const importFile = () =>
    run(async () => {
      const result = await settingsImport();
      if (!result) return null;
      await load();
      return [
        t("advanced.imported", {
          providers: result.providers,
          commands: result.commands,
          skipped: result.skipped,
        }),
        ...(result.providers > 0 ? [t("advanced.importKeys")] : []),
        ...(result.hotkeyKept ? [t("advanced.hotkeyKept")] : []),
      ];
    });

  onMount(() => {
    load().catch((e: unknown) => (limitStatus = { ok: false, text: refusalText(e) }));
  });
</script>

<form class="group" onsubmit={saveLimit}>
  <label class="field">
    {t("advanced.maxInput")}
    <input bind:value={maxInputChars} type="number" min={range[0]} max={range[1]} step="1000" disabled={readOnly} />
  </label>
  <p class="hint">{t("advanced.maxInputHint", { min: range[0], max: range[1] })}</p>
  <div class="buttons">
    <button type="submit" class="primary" disabled={readOnly}>{t("advanced.save")}</button>
  </div>
  {#if limitStatus}
    <p class={limitStatus.ok ? "ok" : "error"} role={limitStatus.ok ? "status" : "alert"}>{limitStatus.text}</p>
  {/if}
</form>

<section class="group">
  <h2>{t("advanced.backup")}</h2>
  <p class="hint">{t("advanced.backupHint")}</p>
  <div class="buttons">
    <button type="button" disabled={busy} onclick={exportFile}>{t("advanced.export")}</button>
    <button type="button" disabled={busy || readOnly} onclick={importFile}>{t("advanced.import")}</button>
  </div>
  {#if fileStatus}
    {#each fileStatus.lines as line, index (index)}
      <p class={fileStatus.ok ? "ok" : "error"} role={fileStatus.ok ? "status" : "alert"}>{line}</p>
    {/each}
  {/if}
</section>
