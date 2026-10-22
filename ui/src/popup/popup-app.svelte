<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import * as ipc from "../lib/ipc";
  import { keyAction } from "../lib/popup-keymap";
  import ClickToFocusHint from "./click-to-focus-hint.svelte";
  import CommandList from "./command-list.svelte";
  import { reportFirstFrame } from "./popup-frame-report";
  import { PopupSession } from "./popup-session.svelte";
  import PromptInput from "./prompt-input.svelte";
  import ProviderSetupForm from "./provider-setup-form.svelte";
  import ResponseView from "./response-view.svelte";
  import ResultActions from "./result-actions.svelte";
  import SelectionPreview from "./selection-preview.svelte";

  const session = new PopupSession();
  let prompt = $state("");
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
        return view?.pasteAllowed ? session.apply("insertBelow") : undefined;
      case "copy":
        return session.apply("copy");
      case "regenerate":
        return session.regenerate();
      case "stop":
        return session.stop();
      case "close":
        return session.close();
    }
  }

  function onfocus() {
    session.focused = true;
    input?.focus();
  }

  function setupDone() {
    session.showSetup = false;
    void session.loadProvider();
    input?.focus();
  }

  onMount(() => {
    // Page loaded (hidden): startup measurement. No rAF — hidden pages may not paint.
    ipc.popupFramePresented(0, document.hasFocus()).catch((e: unknown) =>
      console.error("popup_frame_presented failed", e),
    );
    ipc.sessionCommands().then(
      (commands) => (session.commands = commands),
      (e: unknown) => console.error("session_commands failed", e),
    );
    const unlisteners = [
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

<main class="popup" class:unfocused={!session.focused}>
  {#if !session.focused}
    <ClickToFocusHint />
  {/if}
  {#if session.showSetup}
    <ProviderSetupForm
      status={session.provider}
      onsaved={setupDone}
      onreset={() => void session.loadProvider()}
      oncancel={() => (session.showSetup = false)}
    />
  {:else if view}
    <SelectionPreview {view} />
    {#if !view.locked}
      {#if session.state === "ready"}
        <CommandList
          commands={session.commands}
          enabled={!!view.selection}
          name={(c) => session.commandName(c)}
          onrun={(index) => session.runCommand(index)}
        />
      {/if}
      {#if showAnswer}
        <ResponseView
          answer={session.answer}
          sessionState={session.state}
          error={view.error}
          onsetup={() => (session.showSetup = true)}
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
</main>

<style>
  :global(:root) {
    --accent: #2563eb;
    --warn: #b45309;
    --border: color-mix(in srgb, currentColor 30%, transparent);
    --surface: color-mix(in srgb, currentColor 7%, transparent);
  }

  :global(html, body) {
    margin: 0;
    font-family: "Segoe UI Variable", "Segoe UI", system-ui, sans-serif;
    font-size: 14px;
    color: #1f1f1f;
    background: #ffffff;
  }

  @media (prefers-color-scheme: dark) {
    :global(:root) {
      --accent: #3b82f6;
      --warn: #f59e0b;
    }

    :global(html, body) {
      color: #f3f3f3;
      background: #202020;
    }
  }

  .popup {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
  }

  .unfocused :global(textarea) {
    opacity: 0.6;
  }

  .notice {
    margin: 0;
    font-size: 12px;
    color: var(--warn);
  }
</style>
