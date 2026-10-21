# Red-Team Plan Review: Assumption Destroyer + Scope Auditor

- Plan: `plans/261021-1640-askanywhere-windows-v1/`
- Reviewer: code-reviewer (Assumption Destroyer / Scope Auditor)
- Date: 2026-10-21
- Verified externally: `global-hotkey` Windows impl (RegisterHotKey with `MOD_NOREPEAT`; Pressed on WM_HOTKEY, Released via 50 ms `GetAsyncKeyState` polling thread); `keyring` 3.x has no default features and silently falls back to the mock in-memory store without `windows-native`.

---

## Finding 1: Popup activation is assumed to succeed. If it fails, the user's keystrokes overwrite the selection in the target app
- **Severity:** Critical
- **Location:** Phase 2, section "Key mechanics to get right" (Popup show without activation)
- **Flaw:** The plan treats `SetForegroundWindow(popup)` as if it always works. Windows' foreground-lock rules only allow it when the calling process "received the last input event" (or meets another listed condition). Between WM_HOTKEY and activation the plan does three things: it injects key-ups and the 0xE8 mask key, it injects Ctrl+C into the target, and it waits up to 300 ms + 400 ms. Each of these can cost us foreground rights, and so can the user clicking or typing during that wait. Paste has a verification step (`GetForegroundWindow()==target`). Popup activation has none, and no fallback.
- **Failure scenario:** The user selects a paragraph in Word and presses Ctrl+Alt+Space. The popup appears without activation. Capture takes the clipboard path (about 350 ms). `SetForegroundWindow` returns FALSE and only flashes. The user presses `1` to run "Fix grammar". Word is still foreground with the paragraph selected, so the paragraph becomes the character "1". `Esc`/`Enter` also go to Word. This is direct data loss in the flagship acceptance flow (plan.md:64).
- **Evidence:** `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:36` "`ShowWindow(SW_SHOWNOACTIVATE)` + `WS_EX_NOACTIVATE` during capture, then clear ex-style, `SetForegroundWindow(popup)`, WebView2 `MoveFocus(PROGRAMMATIC)`". This has no verify step, unlike line 37 "verify `GetForegroundWindow()==target.hwnd`". The keymap in `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:32` binds bare digits "1–9 | run command N", which are destructive if they land in the target.
- **Suggested fix:** After activation, check `GetForegroundWindow()==popup_hwnd`, and check that the WebView2 controller has focus (`GotFocus` event). If the check fails, retry with `AllowSetForegroundWindow` / `AttachThreadInput`, or keep the popup in a "click to focus" state that never hints at bare-digit input. Do not use tao's `set_focus()`: its Alt-key injection trick triggers Office KeyTips in the target. Add a spike gate row: "popup gets focus in 50/50 runs after clipboard-path capture, including when the user clicks during capture."

## Finding 2: The fixed 300 ms clipboard restore races the target's paste, and the snapshot it restores can be minutes old
- **Severity:** Critical
- **Location:** Phase 2 "Key mechanics" (Paste); Phase 3 "Implementation Steps" step 8
- **Flaw:** There are two separate problems.
  - (a) Restore runs on a fixed timer, not when the target has actually read the clipboard. Chromium/Electron (Chrome, Zalo, VS Code, new Outlook), Word with large pastes, and any app on a loaded 2-vCPU VM (phase-08:51) can read the clipboard more than 300 ms after Ctrl+V.
  - (b) The plan never says which snapshot gets restored. Only the capture-time snapshot exists (phase-02:29). The session can live for minutes while streaming or doing follow-ups (phase-03:20). During that time the user may copy something new, either in another app or with our own Copy (phase-03:56 "Copy → clipboard only, no restore"). Restoring the capture-time snapshot after Replace silently destroys that newer clipboard content.
- **Failure scenario:**
  - (a) In Zalo, Replace writes the result, sends Ctrl+V, and restores the old clipboard at 300 ms. Electron's async paste then reads the old clipboard, so the user's previous clipboard content goes into the chat input, which may get sent. That is a "never paste wrong text" violation.
  - (b) The user presses Copy (result goes to clipboard), types a follow-up, then presses Replace. Replace restores the capture-time snapshot, so the Copy result is gone.
- **Evidence:** `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:37` "write payload → Ctrl+V → wait 300 ms (configurable) → restore snapshot" (no consumption signal, no snapshot timing). `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:56` "Copy → clipboard only, no restore". `plans/261021-1640-askanywhere-windows-v1/plan.md:28` "clipboard restored after".
- **Suggested fix:** Take a fresh snapshot immediately before each paste and never reuse the capture snapshot. Write the payload with delayed rendering (`SetClipboardData(fmt, NULL)` and serve it in `WM_RENDERFORMAT`). This gives a definitive "the target read it" signal: restore only after that signal plus a short grace period, or after a long timeout (2–3 s) with a notice. If `GetClipboardSequenceNumber` changes before restore (someone else wrote to the clipboard), skip the restore. Add a gate test that injects an artificial paste delay of 1 s.

## Finding 3: The UIA probe has a single-thread hang problem and side effects in Chromium/Electron. The default "auto" strategy runs it on every app
- **Severity:** High
- **Location:** Phase 2 "Capture order" step 1 and "Risk Assessment"; Phase 6 "Requirements" (capture_strategy)
- **Flaw:**
  - (a) The plan has one dedicated MTA worker thread with a "hard timeout ~50 ms". A timed-out UIA cross-process call cannot be cancelled: it stays blocked until UIA's own connection/transaction timeouts expire (seconds). Every later capture queues behind it and also times out. The plan does not set `IUIAutomation2::put_ConnectionTimeout`/`TransactionTimeout`, and has no strategy for abandoning and respawning the worker. The first cross-process UIA connection to Word/Outlook also commonly takes more than 50 ms, so the first press always falls through to the clipboard path after paying the cost anyway.
  - (b) A UIA client querying TextPattern makes Chromium enable its accessibility tree. That raises RAM and CPU in every Chrome tab for the rest of the session. In Electron apps it can flip VS Code's `editor.accessibilitySupport: auto` into screen-reader-optimized mode (VS Code shows a "screen reader detected" prompt and changes editor behavior). The plan only says it will "measure" this. The default remains `auto`, which means UIA first everywhere, until phase 6 adds per-app rules.
  - (c) The plan does not say what happens when UIA returns `Empty`. If `Empty` is trusted, apps with a broken TextPattern selection (Excel in-cell editor, some contenteditable fields) open in "ask anything" mode even though text is selected. If it is not trusted, the VS Code empty-selection mitigation does not work.
- **Failure scenario:** A hung Electron renderer blocks the UIA thread for 20 s. The next 10 hotkey presses in Notepad all lose their UIA budget plus pay the clipboard path cost. Separately, one hotkey press in VS Code leaves the user's editor in screen-reader mode permanently, and they file a bug.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:28` "UIA on dedicated MTA COM worker thread ... hard timeout ~50 ms".
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:75` "UIA on Chromium/Electron triggers accessibility tree build ... → measure".
  - `plans/261021-1640-askanywhere-windows-v1/phase-06-context-and-per-app-rules.md:18` "`capture_strategy` (auto|uia_only|clipboard_only|...)".
  - The Empty semantics are missing from `phase-02...md:22` "Selected | Empty | Unsupported".
- **Suggested fix:**
  - Use a worker pool, or detect a stuck worker and replace it (mark abandoned, spawn new).
  - Set UIA connection/transaction timeouts explicitly.
  - Ship a built-in exe list that skips UIA for Chromium/Electron/Qt hosts (chrome.exe, msedge.exe, Code.exe, Zalo.exe, Telegram.exe, olk.exe) in phase 2, not phase 6.
  - Define the rule: `Empty` from UIA is trusted only for allowlisted apps; otherwise fall back to clipboard.
  - Add a gate row: "VS Code accessibilitySupport not toggled; Chrome private bytes delta after 1 probe."

## Finding 4: Per-app Insert/Replace keystroke assumptions are wrong for Excel and dangerous for terminals
- **Severity:** High
- **Location:** Phase 3 "Architecture" (Insert below); Phase 6 "Built-in presets" and "Success Criteria"
- **Flaw:**
  - "Right arrow collapses selection" only holds in Excel **Edit** mode. In **Enter** mode (the user typed into the cell) or **Ready** mode (the whole cell is selected, not in-cell edit), Right commits the cell and moves to the next one. In Ready mode the captured text also has a trailing `\r\n`. A multi-line plain-text Ctrl+V then splits across several rows, overwriting neighboring cells.
  - Snapshotting an Excel-owned clipboard forces every delay-rendered format to render (Biff12, XML Spreadsheet, EMF/bitmaps of the range). This can take seconds, with no time cap (only a 64 MB size cap), and it ends Excel's copy/cut mode.
  - For terminals the plan only covers capture (Ctrl+Shift+C). Replace/Insert into conhost/PowerShell pastes LLM output, and any newline in it executes as a command.
- **Failure scenario:**
  - The user selects cell B2 in Ready mode and runs Fix grammar → Replace. The result has 3 lines, so B2:B4 get overwritten and B3/B4's data is destroyed.
  - In Windows Terminal (legacy conhost), "Explain" → Insert below pastes a multi-line answer and the lines run as shell commands.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:24` "Insert below: platform sends `End`-equivalent (Right arrow collapses selection) + newline key + paste ... `EXCEL.EXE` → `Alt+Enter`".
  - `plans/261021-1640-askanywhere-windows-v1/phase-06-context-and-per-app-rules.md:55` "in Excel stays in the cell" (only tested for Insert, not Ready-mode Replace).
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:33` "Cap total 64 MB" (size cap only, no time cap).
  - `plans/261021-1640-askanywhere-windows-v1/phase-06-context-and-per-app-rules.md:19` "Windows Terminal → UIA then Ctrl+Shift+C; legacy console → UIA only" (capture only, no paste policy).
- **Suggested fix:**
  - Excel: detect the mode (UIA focused element is the in-cell editor vs the grid cell). For Ready mode, flatten newlines or block Replace with a notice. Use `F2`-aware sequencing, and test Edit, Enter and Ready modes separately.
  - Add a time cap (e.g. 150 ms per format, 500 ms total) to the snapshot, and treat a timeout like an over-cap snapshot.
  - Terminals: Replace/Insert disabled by default (Copy only), or paste with newlines stripped plus a confirmation.

## Finding 5: "Fix grammar → Replace in Word" silently strips the paragraph's formatting
- **Severity:** High
- **Location:** Phase 2 "Capture order" step 2; Phase 6 "Architecture" (Rich paste); plan.md "Acceptance criteria"
- **Flaw:** Capture reads only `CF_UNICODETEXT` (or UIA plain text). The model never sees the original bold, italics, hyperlinks, footnote references, comments or inline images. Phase 6's "rich paste" only renders the **model's** markdown into HTML, so it cannot restore the user's original formatting. Word's UIA text also contains U+FFFC for embedded objects and `\r` paragraph marks. If the pasted text drops or adds the trailing ¶, paragraphs merge or a paragraph style is lost.
- **Failure scenario:** A user fixes grammar in a Word paragraph that has two hyperlinks, one bold term and a footnote. After Replace, the links, bold and footnote are gone. The acceptance check "corrected in place" passes because it only checks the text. Users notice later, in sent documents.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:29` "read `CF_UNICODETEXT`".
  - `plans/261021-1640-askanywhere-windows-v1/phase-06-context-and-per-app-rules.md:28` "Rich paste: `pulldown-cmark` → HTML → CF_HTML" (source is model markdown, not the original formatting).
  - `plans/261021-1640-askanywhere-windows-v1/plan.md:64` "Replace → corrected in place" (no formatting-preservation criterion).
- **Suggested fix:** For rich apps, also capture `CF_HTML` and convert it to markdown for the prompt (links, bold and italics survive the round trip). Detect U+FFFC/objects in the selection: either refuse Replace with a "selection contains objects/footnotes, use Insert/Copy" notice, or restrict to plain paragraphs. Normalize the trailing paragraph mark so it matches the selection. Add the acceptance row "formatted paragraph keeps links/bold".

## Finding 6: The provider adapter contracts are wrong or incomplete, and the secret store can silently be in-memory
- **Severity:** High
- **Location:** Phase 4 "Architecture" (Adapters, Config model) and "Implementation Steps"; Phase 3 "Related Code Files" (keyring impl)
- **Flaw:**
  - Anthropic `/v1/messages` **requires** `max_tokens`, but the plan models it as optional (`max_tokens?`). Without it, every Claude request returns 400.
  - OpenAI reasoning models (o-series, GPT-5 family) reject `max_tokens` (they need `max_completion_tokens`) and reject a non-default `temperature`. Params are stored per provider, not per model.
  - A "minimal 1-token request" test connection on reasoning models returns an empty answer or an error, which reads as a false failure.
  - Gemini: when the prompt itself is blocked there are no `candidates`, only `promptFeedback.blockReason`. Parsing `candidates[0]` gives a parse error instead of `ContentBlocked`.
  - The error map treats any 400 as either ContextTooLong or nothing, and there is no class for "invalid parameter".
  - `keyring` 3.x has **no default features**. Without `windows-native` it silently uses the mock in-memory store: keys "save", tests pass, and the keys are gone after a restart.
- **Failure scenario:**
  - The user adds a Claude key and Test connection passes (the plan's test may hit `/v1/models`). The first real command returns "unknown error" because `max_tokens` is missing.
  - An OpenAI user picks o4-mini or gpt-5 and every request returns 400 "Unsupported parameter: max_tokens".
  - In beta, users report "key disappears after reboot" because of the mock keyring.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-04-providers-and-secrets.md:25` "`params: { temperature?, max_tokens? }`" (per provider, optional).
  - `plans/261021-1640-askanywhere-windows-v1/phase-04-providers-and-secrets.md:20` "minimal 1-token request or `/models`".
  - `plans/261021-1640-askanywhere-windows-v1/phase-04-providers-and-secrets.md:23` "parse `candidates[0].content.parts[].text`, `finishReason`, safety blocks".
  - `plans/261021-1640-askanywhere-windows-v1/phase-04-providers-and-secrets.md:37` (the 400 mapping covers only context length).
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:43` "`keyring_secrets_store.rs` (impl via `keyring`)" (no feature flag stated).
- **Suggested fix:**
  - Anthropic adapter always sends `max_tokens` (default 4096, clamped per model).
  - The OpenAI-compatible adapter keeps a model-capability table (or retries once on the "unsupported parameter" error with `max_completion_tokens` and without temperature).
  - Test connection = `/models` plus key validity, never a 1-token generation.
  - Gemini: handle `promptFeedback.blockReason`, and treat `finishReason` values SAFETY/RECITATION/PROHIBITED_CONTENT as blocked.
  - Pin `keyring = { version = "3", features = ["windows-native"] }` and add a test that writes a key, drops the store, and reads it back through a fresh `Entry` in a new process.

## Finding 7: Hotkey state is split across 4 phases. This causes double-fire toggling, a way to bypass Pause, and debounce arriving in the last phase
- **Severity:** High
- **Location:** Phase 2 "Hotkey"; Phase 5 "Related Code Files" (hotkey_manager); Phase 6 per-command hotkeys; Phase 7 "Pause"; Phase 8 edge-case "Hotkey pressed during capture/paste"
- **Flaw:**
  - `tauri-plugin-global-shortcut` (`global-hotkey`) on Windows emits **Pressed** on WM_HOTKEY and **Released** from a 50 ms `GetAsyncKeyState` polling thread. A handler that doesn't filter on `ShortcutState::Pressed` toggles the popup open and then closed. (`MOD_NOREPEAT` is set, so auto-repeat is not the issue; the release event is.)
  - Ownership is fragmented. Phase 2 registers inside `spike_flow.rs`. Phase 5 creates `hotkey_manager.rs`. Phase 6 adds per-command ids. Phase 7 creates a separate `pause_state.rs` that "unregisters all hotkeys".
  - Nothing forces hotkey_manager to consult pause state. Changing the hotkey in Settings while paused, or adding a per-command hotkey, re-registers, so Pause is silently undone.
  - Debounce/re-entrancy ("pressed during capture") is deferred to phase 8. Every phase 3–7 test therefore runs without it, and re-entrant captures can stack Ctrl+C injections.
- **Failure scenario:**
  - The user pauses AskAnywhere before a screen share, then edits a custom command's hotkey. All hotkeys come back while the tray still shows "paused".
  - During phase 3 testing, a double-tap fires two captures that interleave clipboard snapshots, so the second snapshot captures our temp clipboard write and "restores" it. The user's clipboard is lost.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:40` "`tauri-plugin-global-shortcut` (RegisterHotKey) `Ctrl+Alt+Space`; pressing again while open closes" (no Pressed-state filter).
  - `plans/261021-1640-askanywhere-windows-v1/phase-07-product-shell.md:17` "Paused → all hotkeys unregistered".
  - `plans/261021-1640-askanywhere-windows-v1/phase-07-product-shell.md:32` "`pause_state.rs`" (separate from `phase-05-commands-and-settings.md:36` "`src-tauri/src/hotkey_manager.rs`").
  - `plans/261021-1640-askanywhere-windows-v1/phase-08-hardening-and-release.md:36` "Hotkey pressed during capture/paste | ignored (debounced)" (arrives in the final phase).
- **Suggested fix:** Create `hotkey_manager` in phase 2 as the single owner: registration table, Pressed-only filter, re-entrancy guard (session state `Capturing|Applying` → ignore), and a pause flag. Every register path goes through it, and pause is a state of the manager, not a separate module. Move the debounce into the phase 2 gate criteria.

## Finding 8: Session lifetime leaks across popup shows. Events carry no session id, closing doesn't cancel, and the warm popup shows stale content
- **Severity:** High
- **Location:** Phase 3 "Architecture" (session state machine, IPC); Phase 2 step 8 (latency instrumentation)
- **Flaw:** The plan says "One session at a time" and that the conversation "lives until popup closes". But:
  - The popup is never destroyed (it is pre-warmed and hidden), so its Svelte state survives a hide.
  - The hotkey "toggles", which hides the popup, and nothing says that hiding cancels the in-flight stream.
  - The `session:chunk`/`session:done` events carry no session or generation id.
  - Per-command hotkeys (phase 6) start streaming immediately, possibly while the previous stream is still running.
- **Failure scenario:**
  - The user hides the popup mid-stream with the hotkey and immediately triggers a new command. Late chunks from the old request arrive and are appended to the new session's response, so Replace pastes a mix of both answers into the document.
  - Separately, at show time the first rendered frame displays the previous session's selected text and answer. That is a privacy leak to a screen-sharer, and it also makes the "first frame <200 ms" metric meaningless, because it measures a stale frame.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:20` "one session at a time; conversation `Vec<Message>` lives until popup closes".
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:25` "events `session:captured`, `session:chunk`, `session:done`, `session:error`" (no id).
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:59` "WM_HOTKEY → ShowWindow → first frame (JS `requestAnimationFrame` → IPC ping)".
  - `plans/261021-1640-askanywhere-windows-v1/phase-06-context-and-per-app-rules.md:21` "open popup directly into streaming state".
- **Suggested fix:**
  - Give each session a monotonic `session_id`, included in every event payload and IPC call. The UI drops events whose id doesn't match, and the core rejects `apply` calls with a stale id.
  - Define hide = cancel the stream plus clear the conversation (or explicitly keep it, but then say so).
  - Clear UI state on hide (before `SW_HIDE`), and measure "first frame showing *current* session skeleton".
  - State machine transition: Streaming plus a new hotkey goes to cancel, then Idle, then Capturing.

## Finding 9: Phase ordering errors and duplicated state. i18n and the settings store are used before the phases that build them, and "phases 6/7 disjoint" is false
- **Severity:** Medium
- **Location:** plan.md "Phases"; Phase 3 "Architecture" (minimal provider config); Phase 4 "Architecture"/"Success Criteria"; Phase 5 step 8; Phase 6/7 "Related Code Files"
- **Flaw:**
  - Phase 4's success criterion requires vi/en error messages, but the i18n store and the Rust string table are created in Phase 7. Phase 5 admits it is only "stub vi/en dictionaries now".
  - Settings persistence has three owners:
    - phase 3 writes an ad-hoc "settings JSON entry";
    - phase 4 introduces `ArcSwap<Settings>` and multi-provider CRUD, but lists no persistence file;
    - phase 5 finally creates `settings_store.rs` with `schema_version` and migrations.
  - Phase 3/4 files have no `schema_version`. Under phase 5 logic they will either fail to load (and be renamed `settings.corrupt-*`, wiping providers) or need an unplanned "v0" migration.
  - plan.md claims phases 6 and 7 touch disjoint files, but:
    - both edit `privacy-tab.svelte` (phase 6 creates it, phase 7 modifies it);
    - phase 7 step 1 "extract all existing UI strings" rewrites every phase 6 Svelte file;
    - phase 7 pause must drive phase 6's `hotkey_manager` changes.
- **Failure scenario:** A developer running phases 6 and 7 in parallel gets merge conflicts across every settings tab. Internal beta testers who configured providers in phase 3/4 builds lose them at phase 5 because their files are flagged corrupt.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-04-providers-and-secrets.md:49` "Each error class shows correct vi/en message (fixture tests)".
  - `plans/261021-1640-askanywhere-windows-v1/phase-07-product-shell.md:28` "i18n: `ui/src/lib/i18n/{vi.json,en.json}` + tiny store".
  - `plans/261021-1640-askanywhere-windows-v1/phase-05-commands-and-settings.md:47` "strings via phase 7 i18n; stub vi/en dictionaries now".
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:26` "Minimal provider config: settings JSON entry".
  - `plans/261021-1640-askanywhere-windows-v1/phase-04-providers-and-secrets.md:26` "Settings held in `ArcSwap<Settings>`" (no store file in lines 30-34).
  - `plans/261021-1640-askanywhere-windows-v1/phase-05-commands-and-settings.md:24` "`schema_version`".
  - `plans/261021-1640-askanywhere-windows-v1/plan.md:60` "Phases 6 and 7 can overlap once 5 lands (disjoint files)".
  - `plans/261021-1640-askanywhere-windows-v1/phase-06-context-and-per-app-rules.md:39` (Create `privacy-tab.svelte`) vs `plans/261021-1640-askanywhere-windows-v1/phase-07-product-shell.md:36` (Modify `privacy-tab.svelte`).
- **Suggested fix:**
  - Move the i18n store and `i18n_strings.rs` into phase 3, so every later string is born keyed.
  - Move the settings schema, atomic store and `schema_version: 1` into phase 3. Phase 4 adds fields only, and phase 5 adds the UI only.
  - Remove the "disjoint files" claim, or serialize 6 then 7.

## Finding 10: The effort and acceptance claims don't hold up. A 5-day spike can't cover its own matrix, and "<2 min to first Replace" ignores getting an API key
- **Severity:** High
- **Location:** plan.md "Phases" and "Acceptance criteria"; Phase 2 "Implementation Steps"; Phase 7 "Onboarding"
- **Flaw:**
  - In 5 days, Phase 2 must build *production* (not throwaway) code for: traits, input injection, all-format clipboard snapshot/restore with byte-compare tests, UIA worker, non-activating popup and focus handoff, DPI positioning, and WebView2 memory-level interop via `webview2-com`. Then it must run a matrix of 2 OSes × 11 apps (Outlook classic and new) × 4 clipboard formats × capture/replace, plus 4 IME variants, 10-minute RAM/CPU runs with and without LOW, 50-run latency, and a report. Just provisioning a Win10 VM with Office, Zalo, Telegram and the IMEs eats a day.
  - If the gate fails, "swap UI to Slint" invalidates the Svelte assumptions in phases 3/5/6/7 (marked/DOMPurify, JSON i18n, Svelte settings) and the IME behavior. No re-plan cost is budgeted.
  - "<2 min first Replace" assumes the user already has a key. A fresh OpenAI/Anthropic user must sign up, verify, add prepaid billing and create a key, which takes well over 2 minutes. Ollama needs a multi-GB model download.
  - Phase 7 measures the claim on a sample textarea inside our own WebView2 (our process). That does not exercise foreign-app capture/paste, SmartScreen, or the WebView2 bootstrapper download.
- **Failure scenario:** The spike runs 2–3 weeks. The gate decision is made on a partial matrix (Win11 only, Outlook classic only), and Win10/new-Outlook failures surface in phase 8. The onboarding criterion is "met" in a test that has nothing in common with the real first-run path, while actual users without keys drop off.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/plan.md:52` "| 2 | Spike gate ... | 1 | 5d |".
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:13` "Build the real (not throwaway) Windows capture/paste/popup path".
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:60` "Run matrix on Win11 + Win10 22H2 ... Outlook (classic + new) ...".
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:78` "Gate fail → swap UI only".
  - `plans/261021-1640-askanywhere-windows-v1/plan.md:68` "Fresh Windows VM: install → first successful Replace <2 min".
  - `plans/261021-1640-askanywhere-windows-v1/phase-07-product-shell.md:26` "sample `<textarea>` in our own webview".
- **Suggested fix:**
  - Re-estimate phase 2 at 10–12 days, or split it: 2a, a throwaway probe of the 8 apps on Win11 (3d, go/no-go); 2b, production platform code plus the full matrix.
  - Budget a contingency re-plan for the Slint branch.
  - Restate the onboarding criterion as "<2 min from installed with an existing key", measure it separately in Notepad (a foreign process), and link "get a free Gemini key" as the fastest path.

---

## Out-of-scope notes (not counted)
- Phase 8 `catch_unwind` boundary (phase-08:20) cannot catch panics inside `extern "system"` WNDPROC/COM callbacks (clipboard owner window, hotkey window). Since Rust 1.81 these abort the process. Plan for an explicit `catch_unwind` inside every callback.
- Model output `<a href>` passes DOMPurify. A click navigates the popup WebView away (CSP doesn't block top-level navigation). Add an `on_navigation` deny rule.

## Unresolved questions
- Does WM_HOTKEY receipt keep foreground-activation rights after our own `SendInput` injections? This needs an empirical spike test (Finding 1).
- Is Replace on formatted Word paragraphs in scope for v1, or is plain-text-only acceptable (Finding 5)?
- Hide popup mid-stream: cancel, or keep the session resumable (Finding 8)?
