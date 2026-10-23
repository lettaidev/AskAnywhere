<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import * as ipc from "../lib/ipc";
  import { keyAction } from "../lib/popup-keymap";
  import { applyPrefs, uiPrefs } from "../lib/ui-prefs";
  import ClickToFocusHint from "./click-to-focus-hint.svelte";
  import ClipboardConsent from "./clipboard-consent.svelte";
  import CommandList from "./command-list.svelte";
  import { reportFirstFrame } from "./popup-frame-report";
  import { PopupSession } from "./popup-session.svelte";
  import PromptInput from "./prompt-input.svelte";
  import ResponseView from "./response-view.svelte";
  import ResultActions from "./result-actions.svelte";
  import SelectionPreview from "./selection-preview.svelte";

  const session = new PopupSession();
  let prompt = $state("");
  /** Bumped after settings change so every string is rendered in the new language. */
  let rendered = $state(0);
  let input: HTMLTextAreaElement | undefined = $state();

  const view = $derived(session.view);
  const showAnswer = $derived(session.answer !== "" || !!view?.error || session.state === "streaming");
  const placeholder = $derived(
    session.finished
      ? t("prompt.followUp")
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
      onButton: !!focus?.closest("button, a"),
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

  onMount(() => {
    // Page loaded (hidden): startup measurement. No rAF — hidden pages may not paint.
    ipc.popupFramePresented(0, document.hasFocus()).catch((e: unknown) =>
      console.error("popup_frame_presented failed", e),
    );
    // The popup stays loaded while hidden: commands, language and theme are reloaded
    // whenever the settings window changes them.
    const loadSettings = () => {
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
        void session.loadProvider().then(() => {
          if (session.provider && !session.provider.configured) session.showSetup = true;
        });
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
<main class="popup" class:unfocused={!session.focused}>
  {#if !session.focused}
    <ClickToFocusHint />
  {/if}
  {#if session.showSetup}
    <section class="setup" role="alert">
      <p>{t(session.provider?.readOnly ? "setup.readOnly" : "setup.none")}</p>
      <button type="button" onclick={openSettings}>{t("setup.open")} <kbd>Enter</kbd></button>
    </section>
  {:else if view}
    <SelectionPreview {view} />
    {#if view.captureDetail === "clipboardConsent"}
      <ClipboardConsent onanswer={(uiaOnly) => session.answerConsent(uiaOnly)} />
    {/if}
    {#if !view.locked}
      {#if session.state === "ready"}
        <CommandList
          commands={session.commands}
          pinned={view.pinned}
          enabled={!!view.selection}
          name={(c) => session.commandName(c)}
          onrun={(index) => session.runCommand(index)}
        />
      {/if}
      {#if showAnswer}
        <ResponseView
          answer={session.answer}
          sessionState={session.state}
          thinking={session.thinking}
          error={view.error}
          onsetup={openSettings}
        />
        <ResultActions
          {view}
          hasAnswer={session.answer.trim() !== ""}
          onapply={(action) => session.apply(action)}
          onregenerate={() => session.regenerate()}
          onstop={() => session.stop()}
        />
      {/if}
      <PromptInput
        bind:value={prompt}
        bind:element={input}
        {placeholder}
        disabled={session.state === "streaming" || session.state === "applying"}
      />
    {/if}
  {/if}
  {#if session.notice}
    <p class="notice" role="alert">{session.notice}</p>
  {/if}
  {#if view && !view.locked && session.state !== "streaming" && session.state !== "applying"}
    <button type="button" class="settings-link" onclick={openSettings}>
      {t("setup.settings")} <kbd>Ctrl+,</kbd>
    </button>
  {/if}
</main>
{/key}

<style>
  .popup {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
  }

  .unfocused :global(textarea) {
    opacity: 0.6;
  }

  .setup {
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: flex-start;
  }

  .setup p {
    margin: 0;
  }

  .setup button {
    padding: 4px 12px;
    font: inherit;
    color: #ffffff;
    background: var(--accent);
    border: 1px solid var(--accent);
    border-radius: 4px;
  }

  .settings-link {
    align-self: flex-end;
    padding: 0;
    font: inherit;
    font-size: 11px;
    color: inherit;
    background: none;
    border: none;
    opacity: 0.6;
  }

  .settings-link:hover,
  .settings-link:focus-visible {
    opacity: 1;
  }

  .notice {
    margin: 0;
    font-size: 12px;
    color: var(--warn);
  }
</style>
