<script lang="ts">
  import { onMount } from "svelte";
  import Icon from "../lib/icon.svelte";
  import { t } from "../lib/i18n";
  import * as ipc from "../lib/ipc";
  import { keyAction } from "../lib/popup-keymap";
  import { applyPrefs, uiPrefs } from "../lib/ui-prefs";
  import { captureStatus } from "./capture-status";
  import ClickToFocusHint from "./click-to-focus-hint.svelte";

  import CommandList from "./command-list.svelte";
  import ModelPicker from "./model-picker.svelte";
  import { reportFirstFrame } from "./popup-frame-report";
  import { PopupSession } from "./popup-session.svelte";
  import PromptInput from "./prompt-input.svelte";
  import ResponseView from "./response-view.svelte";
  import ResultActions from "./result-actions.svelte";
  import ResultHints from "./result-hints.svelte";
  import { hasCommandInput, isScreen } from "./result-state";
  import SelectionPreview from "./selection-preview.svelte";

  const session = new PopupSession();
  let prompt = $state("");
  /** Bumped after settings change so every string is rendered in the new language. */
  let rendered = $state(0);
  let input: HTMLTextAreaElement | undefined = $state();

  const view = $derived(session.view);
  // Finished states count even without text (stopped before the first word): the answer
  // area says so and the footer keeps Regenerate.
  const showAnswer = $derived(
    session.answer !== "" || !!view?.error || session.state === "streaming" || session.finished,
  );
  const placeholder = $derived(
    session.finished
      ? t("prompt.followUp")
      : isScreen(view)
        ? t("prompt.askScreen")
        : view?.selection
          ? t("prompt.askSelection")
          : t("prompt.askAnything"),
  );

  function onkeydown(event: KeyboardEvent) {
    if (session.showSetup) {
      if (event.key === "Escape") session.close();
      if (event.key === "Enter" && !event.repeat) {
        event.preventDefault();
        openSettings();
      }
      return;
    }
    const focus = document.activeElement;
    const action = keyAction(event, {
      state: session.state,
      hasInput: prompt.trim() !== "",
      inCommandList: !!focus?.closest("[data-command-list]"),
      // Enter on the model picker is its own (never send or apply), like on a button.
      onButton: !!focus?.closest("button, a, select"),
    });
    if (!action) return;
    event.preventDefault();
    switch (action.kind) {
      case "command":
        return session.runCommand(action.index);
      case "sendPrompt":
      case "followUp": {
        // The typed text stays if the request was refused (e.g. busy).
        const text = prompt;
        void session.send(text).then((started) => {
          if (started && prompt === text) prompt = "";
        });
        return;
      }
      case "applyDefault":
        return session.apply(view?.defaultAction ?? "copy");
      case "insertBelow":
        return view?.pasteAllowed && !view.insertBlocked ? session.apply("insertBelow") : undefined;
      case "copy":
        return session.apply("copy");
      case "regenerate":
        return session.regenerate();
      case "stop":
        return session.stop();
      case "settings":
        return openSettings();
      case "close":
        return session.close();
    }
  }

  function onfocus() {
    session.focused = true;
    input?.focus();
  }

  const promptEnabled = $derived(session.state !== "streaming" && session.state !== "applying");

  // The prompt exists only once the selection is read (after `popup-shown`) and is disabled
  // while an answer streams, which drops its focus. Focus it whenever it appears or is
  // enabled again, unless the user moved focus to a button, the model picker or the command
  // list.
  $effect(() => {
    if (!input || !promptEnabled || !session.focused || !document.hasFocus()) return;
    if (document.activeElement?.closest("button, a, select, [data-command-list]")) return;
    input.focus();
  });

  let openingSettings = false;

  /** Provider setup lives in the settings window; the popup closes. */
  function openSettings() {
    if (openingSettings) return;
    openingSettings = true;
    ipc
      .openSettings()
      .catch((e: unknown) => console.error("open_settings failed", e))
      .finally(() => (openingSettings = false));
  }

  let quitting = false;

  /** Exits the app like the tray's Quit (the popup closes first). */
  function quitApp() {
    if (quitting) return;
    quitting = true;
    ipc.quitApp().catch((e: unknown) => {
      quitting = false;
      console.error("quit_app failed", e);
    });
  }

  onMount(() => {
    // Page loaded (hidden): startup measurement. No rAF — hidden pages may not paint.
    ipc.popupFramePresented(0, document.hasFocus()).catch((e: unknown) =>
      console.error("popup_frame_presented failed", e),
    );
    // The popup stays loaded while hidden: commands, models, language and theme are
    // reloaded whenever the settings window changes them.
    const loadSettings = () => {
      if (session.provider) {
        session.loadProvider().catch((e: unknown) => console.error("provider_status failed", e));
      }
      ipc.sessionCommands().then(
        (commands) => (session.commands = commands),
        (e: unknown) => console.error("session_commands failed", e),
      );
      uiPrefs().then(
        (prefs) => {
          applyPrefs(prefs);
          rendered += 1;
        },
        (e: unknown) => console.error("ui_prefs failed", e),
      );
    };
    loadSettings();
    // The first popup after start should already know the saved model (a command hotkey's
    // Alt+N may come before `popup-shown` reloads it).
    session.loadProvider(true).catch((e: unknown) => console.error("provider_status failed", e));
    const unlisteners = [
      ipc.onSettingsChanged(loadSettings),
      ipc.onPopupCapturing(({ seq }) => {
        session.capturing(seq);
        prompt = "";
      }),
      ipc.onPopupShown(({ seq, focused }) => {
        session.focused = focused;
        if (focused) input?.focus();
        if (session.id === seq) void session.refresh();
        session.loadProvider(true).then(
          () => {
            if (session.provider && !session.provider.configured) session.showSetup = true;
          },
          (e: unknown) => console.error("provider_status failed", e),
        );
        // Window activation is verified in Rust; the webview's own focus is checked here.
        reportFirstFrame(seq, () => document.hasFocus(), (hasFocus) => {
          if (!hasFocus) session.focused = false;
        });
      }),
      ipc.onChunk(({ sessionId, run, text }) => session.chunk(sessionId, run, text)),
      ipc.onThinking(({ sessionId, run }) => session.thinkingStarted(sessionId, run)),
      ipc.onDone(({ sessionId }) => session.changed(sessionId)),
      ipc.onError(({ sessionId }) => session.changed(sessionId)),
      ipc.onApplyNotice(({ sessionId, outcome }) => session.changed(sessionId, outcome)),
      ipc.onPopupHidden(() => {
        // A warm popup must never show the previous session.
        session.reset();
        prompt = "";
      }),
    ];
    return () => {
      for (const unlisten of unlisteners) void unlisten.then((stop) => stop());
    };
  });
</script>

<svelte:window {onkeydown} {onfocus} />

{#key rendered}
<!-- Frameless card (the window itself has no title bar): the header drags the window from
     anywhere but its controls ("deep": icons inside count too; Tauri never drags from a
     button or the textarea), the × closes like Esc. Layout follows the spotlight design:
     input → commands → answer → action footer. -->
<main class="popup" class:unfocused={!session.focused}>
  <header class="input-area" data-tauri-drag-region="deep">
    <div class="mark" title={t("popup.drag")}>
      <Icon name="sparkles" size={22} />
    </div>
    <div class="field">
      {#if view && !session.showSetup}
        <SelectionPreview {view} />
      {/if}
      {#if session.showSetup}
        <p class="headline">AskAnywhere</p>
      {:else if view?.locked}
        <!-- No prompt: the selection is still being read, or this app is off limits. -->
        <p class="headline locked" role="status">
          {#if view.capture !== "capturing"}<Icon name="lock" size={16} />{/if}
          {captureStatus(view)}
        </p>
      {:else if view}
        <PromptInput
          bind:value={prompt}
          bind:element={input}
          {placeholder}
          disabled={session.state === "streaming" || session.state === "applying"}
        />
      {/if}
    </div>
    <div class="side">
      {#if view && !view.locked && !session.showSetup}
        <!-- A new screen area: the popup closes and the overlay starts (same target app). -->
        <button
          type="button"
          class="icon-button"
          title={t("popup.captureScreen")}
          aria-label={t("popup.captureScreen")}
          disabled={!promptEnabled}
          onclick={() => session.captureScreenArea()}
        >
          <Icon name="scan" size={16} />
        </button>
      {/if}
      {#if session.provider?.model && !session.showSetup}
        {#if session.provider.choices.length > 1}
          <ModelPicker
            choices={session.provider.choices}
            defaultModel={session.provider.model}
            bind:pick={() => session.pick, (pick) => session.choosePick(pick)}
            disabled={!promptEnabled}
            onpicked={() => input?.focus()}
          />
        {:else}
          <span class="model" title={t("popup.model")}>{session.provider.model}</span>
        {/if}
      {/if}
      <button
        type="button"
        class="icon-button close"
        title="{t('hints.close')} (Esc)"
        aria-label={t("hints.close")}
        onclick={() => session.close()}
      >
        <Icon name="x" size={16} />
      </button>
    </div>
  </header>

  {#if !session.focused}
    <ClickToFocusHint />
  {/if}

  {#if session.showSetup}
    <section class="empty setup" role="alert">
      <div class="badge" aria-hidden="true"><Icon name="sparkles" size={20} /></div>
      <p>{t(session.provider?.readOnly ? "setup.readOnly" : "setup.none")}</p>
      <button type="button" class="primary" onclick={openSettings}>
        {t("setup.open")} <kbd>Enter</kbd>
      </button>
    </section>
  {:else if view}
    {#if !view.locked}
      <!-- Stays for the whole session: after an answer, a command starts a new one on the
           same selection or screen area. Off while an answer streams or is being pasted. -->
      <CommandList
        commands={session.commands}
        pinned={view.pinned}
        enabled={hasCommandInput(view)}
        busy={!promptEnabled}
        name={(c) => session.commandName(c)}
        onrun={(index) => session.runCommand(index)}
      />
    {/if}
    {#if !view.locked && showAnswer}
      <ResponseView
        answer={session.answer}
        sessionState={session.state}
        thinking={session.thinking}
        error={view.error}
        models={session.provider?.choices.length ?? 0}
        onsetup={openSettings}
      />
    {:else}
      <div class="empty" aria-hidden="true">
        {#if !view.locked}
          <Icon name="sparkles" size={20} />
          <p>{t("popup.empty")}</p>
        {:else if view.capture !== "capturing"}
          <Icon name="lock" size={20} />
        {/if}
      </div>
    {/if}
    {#if view.truncated}
      <p class="bar-note warn" role="alert">{t("capture.truncated", { max: view.inputLimit })}</p>
    {/if}
    {#if !view.locked && showAnswer}
      <ResultHints {view} hasAnswer={session.answer.trim() !== ""} />
    {/if}
  {:else}
    <div class="empty"></div>
  {/if}
  {#if session.notice}
    <p class="bar-note warn" role="alert">{session.notice}</p>
  {/if}

  <footer class="footer">
    {#if view && !view.locked && !session.showSetup && showAnswer}
      <ResultActions
        {view}
        hasAnswer={session.answer.trim() !== ""}
        onapply={(action) => session.apply(action)}
        onregenerate={() => session.regenerate()}
        onstop={() => session.stop()}
      />
    {:else}
      <div class="keys" aria-hidden="true">
        {#if view && !view.locked && !session.showSetup}
          <span><kbd>↵</kbd> {t("hints.send")}</span>
          <span><kbd>Alt+1…9</kbd> {t("hints.command")}</span>
        {/if}
        <span><kbd>Esc</kbd> {t("hints.close")}</span>
      </div>
    {/if}
    {#if view && !view.locked && !session.showSetup && session.state !== "streaming" && session.state !== "applying"}
      <!-- Icons only next to the answer actions, so the footer stays one line. -->
      <div class="tools">
        <button
          type="button"
          class="settings-link quit"
          title={t("tray.quit")}
          aria-label={t("tray.quit")}
          onclick={quitApp}
        >
          <Icon name="power" size={showAnswer ? 14 : 12} />
          {#if !showAnswer}{t("tray.quit")}{/if}
        </button>
        <button
          type="button"
          class="settings-link"
          title="{t('setup.settings')} (Ctrl+,)"
          aria-label={t("setup.settings")}
          onclick={openSettings}
        >
          <Icon name="settings" size={showAnswer ? 14 : 12} />
          {#if !showAnswer}{t("setup.settings")} <kbd>Ctrl+,</kbd>{/if}
        </button>
      </div>
    {/if}
  </footer>
</main>
{/key}

<style>
  :global(html),
  :global(body) {
    height: 100%;
    overflow: hidden;
    background: var(--card);
  }

  /* The card fills the window; Windows 11 rounds the window's corners (8 px). The border is
     the demo's indigo → purple → pink glow, drawn inside the window. */
  .popup {
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    height: 100vh;
    overflow: hidden;
    background:
      linear-gradient(var(--card), var(--card)) padding-box,
      var(--glow) border-box;
    border: 1px solid transparent;
    border-radius: 8px;
  }

  .input-area {
    display: flex;
    gap: 14px;
    align-items: flex-start;
    padding: 14px 14px 14px 16px;
    border-bottom: 1px solid var(--border-soft);
  }

  .mark {
    display: flex;
    padding-top: 9px;
    color: var(--accent);
    cursor: grab;
  }

  .field {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .unfocused .field :global(textarea) {
    opacity: 0.6;
  }

  .headline {
    display: flex;
    gap: 8px;
    align-items: center;
    margin: 0;
    font-size: 16px;
    color: var(--fg);
  }

  .headline.locked {
    color: var(--fg-2);
  }

  .side {
    display: flex;
    flex-shrink: 0;
    gap: 6px;
    align-items: center;
  }

  .model {
    max-width: 140px;
    padding: 3px 8px;
    overflow: hidden;
    font-size: 11px;
    font-weight: 500;
    color: var(--fg-2);
    text-overflow: ellipsis;
    white-space: nowrap;
    background: var(--surface);
    border: 1px solid var(--border-soft);
    border-radius: 6px;
  }

  .icon-button {
    display: flex;
    padding: 4px;
    color: var(--fg-3);
    background: transparent;
    border: none;
    border-radius: 6px;
  }

  .icon-button:hover {
    color: var(--fg);
    background: var(--surface);
  }

  /* After the hover rule, so a disabled button does not light up. */
  .icon-button:disabled {
    color: var(--fg-3);
    cursor: default;
    background: transparent;
    opacity: 0.4;
  }

  .close:hover {
    color: var(--danger);
  }

  .icon-button:focus-visible,
  .primary:focus-visible,
  .settings-link:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  .empty {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    align-items: center;
    justify-content: center;
    min-height: 0;
    padding: 16px 24px;
    font-size: 13px;
    color: var(--fg-3);
    text-align: center;
  }

  .empty p {
    margin: 0;
  }

  .setup {
    color: var(--fg-2);
  }

  .badge {
    display: flex;
    padding: 10px;
    color: var(--on-accent);
    background: var(--avatar);
    border-radius: 50%;
    box-shadow: var(--avatar-glow);
  }

  .primary {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 6px 14px;
    font: inherit;
    font-size: 13px;
    font-weight: 500;
    color: var(--on-accent);
    background: var(--accent-strong);
    border: none;
    border-radius: 8px;
  }

  .primary kbd {
    font-size: 11px;
    opacity: 0.8;
  }

  .bar-note {
    margin: 0;
    padding: 6px 16px;
    font-size: 12px;
    border-top: 1px solid var(--border-soft);
  }

  .warn {
    color: var(--warn);
    background: var(--warn-soft);
  }

  .footer {
    display: flex;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
    min-height: 36px;
    padding: 4px 8px;
    font-size: 11px;
    color: var(--fg-3);
    background: var(--card-2);
    border-top: 1px solid var(--border-soft);
  }

  .keys {
    display: flex;
    gap: 14px;
    padding: 0 6px;
  }

  .keys kbd,
  .settings-link kbd {
    padding: 0 4px;
    font-size: 10px;
    color: var(--fg-2);
    background: var(--surface);
    border: 1px solid var(--border-soft);
    border-radius: 4px;
  }

  .settings-link {
    display: flex;
    flex-shrink: 0;
    gap: 6px;
    align-items: center;
    padding: 4px 8px;
    font: inherit;
    font-size: 11px;
    color: var(--fg-3);
    background: none;
    border: none;
    border-radius: 6px;
  }

  .settings-link:hover {
    color: var(--fg);
    background: var(--surface);
  }

  .tools {
    display: flex;
    flex-shrink: 0;
    gap: 2px;
  }

  .quit:hover {
    color: var(--danger);
  }
</style>
