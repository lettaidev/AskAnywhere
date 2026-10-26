<script lang="ts">
  import { untrack } from "svelte";
  import { errorText } from "./error-text";
  import Icon from "./icon.svelte";
  import { dictionaries, messageKey, t } from "./i18n";
  import { PRESETS, endpointPreview, isLocalUrl } from "./provider-presets";
  import {
    type ApiFormat,
    isErrorView,
    type KeyInput,
    type ProviderInput,
    type ProviderView,
    providerTest,
    providerUpsert,
  } from "./settings-client";

  // Provider form shared by the settings window and the first-run guide. One shape for every
  // server: API format, name, base URL, its models (one is the default), optional key. The
  // key field is write-only: a saved key is never shown, only kept, replaced or removed.

  let {
    initial,
    readOnly,
    onsaved,
    oncancel,
  }: {
    /** The provider being edited, or null for a new one. */
    initial: ProviderView | null;
    readOnly: boolean;
    onsaved: (id: string) => void;
    oncancel: () => void;
  } = $props();

  // Initial values only: the form is edited locally, then saved.
  const start = untrack(() => initial);
  let presetId = $state(start ? "" : "custom");
  let name = $state(start?.name ?? "");
  let apiFormat = $state<ApiFormat>(start?.apiFormat ?? "openai");
  let baseUrl = $state(start?.baseUrl ?? "");
  /** The default model, one of `models`. */
  let model = $state(start?.model ?? "");
  let models = $state<string[]>(start ? [...start.models] : []);
  /** Typed into the add field, not added yet. */
  let newModel = $state("");
  let streaming = $state(start?.streaming ?? true);
  let firstTokenTimeoutSecs = $state(start?.firstTokenTimeoutSecs ?? 30);
  let maxTokens = $state(start?.maxTokens ?? 4096);
  let apiKey = $state("");
  let clearKey = $state(false);
  /** Models the server listed on Test connection (suggestions for the add field). */
  let serverModels = $state<string[]>([]);
  let testResult = $state<{ ok: boolean; text: string; detail?: string } | null>(null);
  let error = $state("");
  let busy = $state(false);

  const endpoint = $derived(endpointPreview(apiFormat, baseUrl));
  const local = $derived(isLocalUrl(baseUrl));
  // A saved key belongs to the saved origin; another origin needs its own key.
  const keyKept = $derived(!!start?.hasKey && !clearKey && origin(baseUrl) === origin(start?.baseUrl ?? ""));

  function origin(url: string): string {
    try {
      return new URL(url.trim()).origin;
    } catch {
      return "";
    }
  }

  function applyPreset() {
    const preset = PRESETS.find((p) => p.id === presetId);
    if (!preset) return;
    if (preset.name) name = preset.name;
    apiFormat = preset.apiFormat;
    baseUrl = preset.baseUrl;
    model = preset.model;
    models = preset.model ? [preset.model] : [];
    firstTokenTimeoutSecs = preset.firstTokenTimeoutSecs;
    serverModels = [];
    testResult = null;
  }

  /** Adds the typed model; the first one becomes the default. */
  function addModel() {
    const name = newModel.trim();
    if (!name) return;
    if (!models.includes(name)) models.push(name);
    if (!model) model = name;
    newModel = "";
  }

  function removeModel(name: string) {
    models = models.filter((m) => m !== name);
    if (model === name) model = models[0] ?? "";
  }

  function input(): ProviderInput {
    // A name still in the add field counts too (typed, then Save or Test).
    addModel();
    return {
      id: start?.id ?? null,
      name,
      apiFormat,
      baseUrl,
      model,
      models: [...models],
      streaming,
      firstTokenTimeoutSecs: Number(firstTokenTimeoutSecs),
      maxTokens: Number(maxTokens),
    };
  }

  function key(): KeyInput {
    if (apiKey.trim()) return { kind: "replace", value: apiKey };
    return clearKey ? { kind: "clear" } : { kind: "keep" };
  }

  function test() {
    busy = true;
    testResult = null;
    providerTest(input(), key()).then(
      (result) => {
        busy = false;
        serverModels = result.models ?? [];
        if (result.models === null) {
          testResult = { ok: true, text: t("form.testOkNoList") };
        } else if (model.trim() && !result.models.includes(model.trim())) {
          testResult = { ok: false, text: t("form.testModelMissing", { count: result.models.length }) };
        } else {
          testResult = { ok: true, text: t("form.testOk", { count: result.models.length }) };
        }
      },
      (failure: unknown) => {
        busy = false;
        if (!isErrorView(failure)) {
          testResult = { ok: false, text: t("error.internal") };
        } else if (failure.status === null && `provider.error.${failure.code}` in dictionaries.en) {
          // The form's own values were refused (no request was sent).
          testResult = { ok: false, text: t(messageKey(`provider.error.${failure.code}`, "error.internal")) };
        } else {
          testResult = { ok: false, text: errorText(failure), detail: failure.detail ?? undefined };
        }
      },
    );
  }

  function onsubmit(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    error = "";
    providerUpsert(input(), key()).then(
      (id) => {
        busy = false;
        apiKey = "";
        onsaved(id);
      },
      (code: unknown) => {
        busy = false;
        error = t(messageKey(`provider.error.${String(code)}`, "provider.error.notSaved"));
      },
    );
  }
</script>

<form class="provider-form" {onsubmit} aria-label={t(start ? "form.editTitle" : "form.addTitle")}>
  <h2>{t(start ? "form.editTitle" : "form.addTitle")}</h2>
  {#if !start}
    <label>
      {t("form.preset")}
      <select bind:value={presetId} onchange={applyPreset}>
        {#each PRESETS as preset (preset.id)}
          <option value={preset.id}>
            {preset.name
              ? `${preset.name}${preset.apiFormat === "anthropic" ? ` (${t("form.formatAnthropic")})` : ""}`
              : t("form.presetCustom")}
          </option>
        {/each}
      </select>
    </label>
  {/if}
  <label>
    {t("form.name")}
    <input bind:value={name} required maxlength="60" autocomplete="off" />
  </label>
  <fieldset>
    <legend>{t("form.apiFormat")}</legend>
    <label class="inline">
      <input type="radio" bind:group={apiFormat} value="openai" />
      {t("form.formatOpenai")}
    </label>
    <label class="inline">
      <input type="radio" bind:group={apiFormat} value="anthropic" />
      {t("form.formatAnthropic")}
    </label>
  </fieldset>
  <label>
    {t("form.baseUrl")}
    <input bind:value={baseUrl} type="url" required spellcheck="false" autocomplete="off" />
  </label>
  {#if endpoint}
    <p class="hint">{t("form.endpoint")} <code>{endpoint}</code></p>
  {/if}
  <fieldset class="models">
    <legend>{t("form.models")}</legend>
    {#if models.length}
      <ul>
        {#each models as name (name)}
          <li>
            <label class="inline" title={t("form.modelDefault")}>
              <input type="radio" bind:group={model} value={name} />
              <code>{name}</code>
              {#if name === model}<span class="tag">{t("form.modelDefault")}</span>{/if}
            </label>
            <button
              type="button"
              class="remove"
              title={t("form.modelRemove", { model: name })}
              aria-label={t("form.modelRemove", { model: name })}
              onclick={() => removeModel(name)}
            >
              <Icon name="x" size={14} />
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <div class="add">
      <input
        bind:value={newModel}
        list="model-list"
        required={models.length === 0}
        spellcheck="false"
        autocomplete="off"
        placeholder={t("form.modelAddPlaceholder")}
        aria-label={t("form.modelAddPlaceholder")}
        onkeydown={(e) => {
          // Enter adds the model instead of saving the form.
          if (e.key === "Enter") {
            e.preventDefault();
            addModel();
          }
        }}
      />
      <button type="button" disabled={!newModel.trim()} onclick={addModel}>{t("form.modelAdd")}</button>
    </div>
    <datalist id="model-list">
      {#each serverModels.filter((m) => !models.includes(m)) as name (name)}
        <option value={name}></option>
      {/each}
    </datalist>
    <p class="hint">{t("form.modelsHint")}</p>
  </fieldset>
  <label>
    {t(local ? "form.apiKeyOptional" : "form.apiKey")}
    <input
      bind:value={apiKey}
      type="password"
      autocomplete="off"
      placeholder={keyKept ? t("form.apiKeySaved") : ""}
    />
  </label>
  {#if start?.hasKey}
    <label class="inline">
      <input type="checkbox" bind:checked={clearKey} disabled={!!apiKey.trim()} />
      {t("form.clearKey")}
    </label>
  {/if}
  <details>
    <summary>{t("form.advanced")}</summary>
    <label class="inline">
      <input type="checkbox" bind:checked={streaming} />
      {t("form.streaming")}
    </label>
    <label>
      {t("form.firstTokenTimeout")}
      <input bind:value={firstTokenTimeoutSecs} type="number" min="5" max="600" />
    </label>
    {#if apiFormat === "anthropic"}
      <label>
        {t("form.maxTokens")}
        <input bind:value={maxTokens} type="number" min="16" max="200000" />
      </label>
      <p class="hint">{t("form.maxTokensHint")}</p>
    {/if}
  </details>
  {#if testResult}
    <p class={testResult.ok ? "ok" : "error"} role="status">{testResult.text}</p>
    {#if testResult.detail}
      <p class="hint detail">{testResult.detail}</p>
    {/if}
  {/if}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  <div class="buttons">
    <button type="submit" class="primary" disabled={busy || readOnly}>{t("form.save")}</button>
    <button type="button" disabled={busy} onclick={test}>{t("form.test")}</button>
    <button type="button" onclick={oncancel}>{t("form.cancel")}</button>
  </div>
</form>

<style>
  .provider-form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  h2 {
    margin: 0;
    font-size: 15px;
  }

  label,
  fieldset {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
  }

  fieldset {
    flex-direction: row;
    gap: 16px;
    margin: 0;
    padding: 8px 12px;
    border: 1px solid var(--border);
    border-radius: 8px;
  }

  legend {
    padding: 0 4px;
  }

  .models {
    flex-direction: column;
    gap: 6px;
  }

  .models ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .models li {
    display: flex;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
  }

  .models code {
    overflow-wrap: anywhere;
  }

  .tag {
    padding: 0 6px;
    font-size: 11px;
    color: var(--accent-text);
    background: var(--accent-soft);
    border-radius: 8px;
  }

  .remove {
    display: flex;
    padding: 2px;
  }

  .add {
    display: flex;
    gap: 6px;
  }

  .add input {
    flex: 1;
    min-width: 0;
  }

  .inline {
    flex-direction: row;
    gap: 6px;
    align-items: center;
    font-size: 13px;
  }

  /* Inputs, buttons, hints and messages take the shared page look (settings-form.css). */
  details {
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 13px;
  }

  details[open] > :not(summary) {
    margin-top: 6px;
  }

  p {
    margin: 0;
  }
</style>
