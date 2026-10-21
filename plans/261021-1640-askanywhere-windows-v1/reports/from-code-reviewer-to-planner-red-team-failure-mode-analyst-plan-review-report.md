# Red-team plan review — Failure Mode Analyst / Flow Tracer

Plan: `plans/261021-1640-askanywhere-windows-v1/` (plan.md + phases 1–8). Background: `plans/reports/brainstorm-261021-1640-askanywhere-architecture-report.md`.
Method: traced capture, paste, session state machine and panic boundary step by step against the plan text. Every cited line was checked against the files. The §7 invariant used as yardstick: "never lose clipboard/original text · never paste into wrong app" (`plans/reports/brainstorm-261021-1640-askanywhere-architecture-report.md:14`).

---

## Finding 1: Clipboard snapshot lives only in RAM, so a crash, kill or update during the write/restore window loses the user's clipboard permanently. The verify-fail path also drops it on purpose.
- **Severity:** Critical
- **Location:** Phase 2, section "Key mechanics to get right" (Clipboard snapshot, Paste); Phase 8, sections "Architecture" (Panic boundary) and "Edge-case matrix"
- **Flaw:** The snapshot is held as in-process HGLOBAL copies. No journal on disk, no "our content still on clipboard" marker, and no startup recovery. Two windows put foreign content on the user's clipboard: (a) capture: from the source app's Ctrl+C until restore, which can be up to 400 ms or longer; (b) paste: from writing the payload, through the 300 ms wait, until restore. Anything that ends the process inside either window means the original clipboard is gone. On top of that, the plan deliberately throws the snapshot away on verify failure ("keep result on clipboard").
- **Failure scenario:** User has a 20 MB screenshot on the clipboard and triggers Replace. The payload is written, then (i) a panic in an `extern "system"` callback aborts the process (see F9), (ii) the NSIS updater from phase 7 "Install & restart" kills the process, (iii) the user logs off or shuts down, or (iv) Task Manager kills a hung instance. On next launch the clipboard holds the AI answer and the screenshot is unrecoverable. Separately: the user switches to another app and closes the target, then presses Replace. The verify fails and the AI result overwrites their clipboard with no restore. That breaks the acceptance criterion "prior clipboard byte-identical".
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:33` — "enumerate formats, copy HGLOBAL bytes" (in memory only; no persistence step)
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:37` — "write payload → Ctrl+V → wait 300 ms (configurable) → restore snapshot. Verify fail → keep result on clipboard, return `TargetUnavailable`."
  - `plans/261021-1640-askanywhere-windows-v1/phase-08-hardening-and-release.md:34` — "Target closed before Replace | result on clipboard + notice" (overwrites with no restore)
  - `plans/261021-1640-askanywhere-windows-v1/phase-07-product-shell.md:21` — "prompt 'Install & restart'" (no "wait for session idle / restore first" guard)
  - `plans/261021-1640-askanywhere-windows-v1/plan.md:64` — "prior clipboard byte-identical"
- **Suggested fix:** (1) Before any clipboard-mutating step, write the snapshot to a DPAPI-protected journal file `%LOCALAPPDATA%\AskAnywhere\clipboard-journal.bin` together with the clipboard sequence number seen after our write. On startup, if the journal exists and the current clipboard is still ours (sequence number matches, or a private registered format `AskAnywhere.Temp` is present), restore it and then delete the journal. (2) Use an RAII `ClipboardRestoreGuard` that restores in `Drop`, including during unwind. (3) Verify-fail / target-closed: do not overwrite the clipboard. Keep the result in the popup with an explicit "Copy" button, so overwriting is the user's choice. (4) Updater and Quit wait until session state is `Idle` and the journal is empty.

## Finding 2: The fixed 300 ms restore races the target's lazy paste read, and restore runs even if someone else wrote the clipboard in the meantime.
- **Severity:** Critical
- **Location:** Phase 2, section "Key mechanics to get right" (Paste)
- **Flaw:** Ctrl+V is an injected keystroke handled whenever the target's message queue gets to it. The target reads the clipboard later still, sometimes on another thread or via OLE. Busy Word/Outlook, Excel recalculating, Electron apps (async clipboard IPC to the main process), RDP/Citrix, and anything under load can take more than 300 ms. Nothing confirms the paste happened. Restore is also unconditional: it does not check that the clipboard still holds our payload.
- **Failure scenario:** (a) Word is autosaving to OneDrive. Ctrl+V gets processed after 450 ms, by which time the user's old clipboard (say a password or a different paragraph) has been restored. Word pastes that over the user's selected text instead of the AI result. That is user text destroyed and replaced with unrelated or sensitive content. (b) In the 300 ms window, Ditto or the user (via a second keyboard macro, or a password manager auto-clearing the clipboard) writes something new. Our restore then overwrites it. (c) A clipboard manager is holding the clipboard open when restore runs. `OpenClipboard` retry is specified only for snapshot (`:33`), not for restore, so the restore fails and the snapshot is dropped.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:37` — "Ctrl+V → wait 300 ms (configurable) → restore snapshot" (time-based only; no read confirmation, no sequence check, no restore-failure path)
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:33` — "`OpenClipboard` with retry (busy)" (retry stated for snapshot only)
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:67` — gate checks restore byte-identity only; it never checks that the *pasted content* is correct under load
- **Suggested fix:** Publish the payload with **delayed rendering** (`SetClipboardData(CF_UNICODETEXT, NULL)` and answer `WM_RENDERFORMAT` on our clipboard-owner HWND). That gives an exact "target actually read" signal. Restore after render plus a grace period (e.g. 150 ms), with a hard ceiling (e.g. 3 s) after which the result stays and the journal from F1 is kept. Restore only if `GetClipboardSequenceNumber()` still equals the value right after our write. Otherwise someone else owns the clipboard now: skip the restore and drop the journal. Add an `OpenClipboard` retry with backoff on restore, and on final failure keep the journal and show a toast. Gate test: paste into Word while it saves a 50 MB document, and into an Electron app under CPU stress.

## Finding 3: The paste flow never says which snapshot it restores, so a capture-time snapshot can overwrite newer user clipboard content.
- **Severity:** High
- **Location:** Phase 2, section "Key mechanics" (Paste vs Clipboard snapshot); Phase 3, Implementation step 8
- **Flaw:** Following the trace: capture takes snapshot S1 and restores it right after reading (`:29`). Streaming then runs for seconds to minutes. Paste says "restore snapshot" without saying a new snapshot S2 is taken at paste time. On the UIA capture path no snapshot was ever taken. If the implementation reuses S1, every clipboard change the user made in between is overwritten. If it takes S2, the over-cap and incomplete cases (`:33`) have no paste-side behavior defined.
- **Failure scenario:** While the answer streams, the user copies a URL in Chrome, comes back, and presses Ctrl+Shift+C (Copy) to grab the result, then presses Enter (Replace). Replace restores the hotkey-time clipboard, which wipes both the URL and the explicitly copied result. Or: the user's clipboard holds a 100 MB Excel range at paste time, S2 fails the cap, and the plan doesn't say whether to paste anyway (losing the clipboard) or refuse.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:29` — "read `CF_UNICODETEXT` → restore snapshot" (S1 already consumed at capture)
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:37` — "write payload → Ctrl+V → wait 300 ms … → restore snapshot" (no "take snapshot" step)
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:56` — "Copy → clipboard only, no restore" (later Replace interaction undefined)
- **Suggested fix:** State it explicitly: Paste = `snapshot S2 (fresh, at paste time) → journal → write → Ctrl+V → confirm read → conditional restore S2`. If S2 is over cap or incomplete, refuse Replace/Insert, keep the result in the popup and say why. Never paste without a restorable snapshot. Add a test: Copy, then Replace leaves the result on the clipboard? Pick the intended behavior and test it.

## Finding 4: Focus and keyboard races. Popup activation is never checked, check-then-Ctrl+V has a gap, and keys still held from the popup leak into the target, including message sends in Zalo/Telegram.
- **Severity:** Critical
- **Location:** Phase 2, section "Key mechanics" (Popup show, Paste, Held modifiers); Phase 3, sections "Keymap" and "Architecture" (Insert below)
- **Flaw:**
  1. `SetForegroundWindow(popup)` runs after capture, 50–400 ms after the hotkey. If the user's own keystroke arrives in the meantime, our process no longer "received the last input event", Windows' foreground lock refuses, and the call quietly does nothing. The plan checks foreground only for the paste direction.
  2. Paste checks `GetForegroundWindow()==target` and then does clipboard work before `SendInput`. In that gap a toast, a UAC prompt, an Alt+Tab or a new Teams window can take focus, and `SendInput` goes to whatever is in the foreground.
  3. Paste is triggered *from popup keys*: Enter, or Ctrl+Enter. The plan only releases held modifiers on the capture path. At paste time Enter or Ctrl can still be physically down. Auto-repeat or key-up then reaches the target, and an injected Shift+Enter turns into Ctrl+Shift+Enter.
  4. Injected modifier key-ups while the user still holds the key physically get undone by auto-repeat key-downs (modifiers do auto-repeat), so Ctrl+C can arrive as Ctrl+Alt+C.
- **Failure scenario:** The user presses the hotkey in Word and immediately types "1" (the command number). Activation is refused, so the "1" goes to Word and **replaces the selected paragraph with "1"**. Another case: Ctrl+Enter (Insert below) in Telegram set to Ctrl+Enter-to-send. Ctrl is still held when we inject Shift+Enter → Ctrl+Shift+Enter, or the newline turns into a send, and the half-written message goes to the contact. That directly breaks the phase 6 criterion "never sends the message".
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:36` — "then clear ex-style, `SetForegroundWindow(popup)`, WebView2 `MoveFocus(PROGRAMMATIC)`" (no check, no fallback)
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:37` — "`SetForegroundWindow(target.hwnd)` → verify … → write payload → Ctrl+V" (clipboard work sits between the check and the injection; no modifier-release step)
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:32` — the held-modifier logic is described generically; the paste sequence never invokes it
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:34` — "Ctrl+Enter | … | Insert below"; `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:24` — "`Zalo.exe`/`Telegram.exe` → `Shift+Enter`"
  - `plans/261021-1640-askanywhere-windows-v1/phase-06-context-and-per-app-rules.md:55` — "Insert below in Zalo/Telegram never sends the message"
- **Suggested fix:** (a) After activating the popup, check `GetForegroundWindow()==popup`. On failure, retry once with the `AllowSetForegroundWindow`/`AttachThreadInput` technique. If it still fails, show the popup as "click or press hotkey to focus" and make sure we never rely on keys reaching it. (b) Paste sequence: hide popup → **wait until every physical key is up** (`GetAsyncKeyState` over 0x08–0xFE, including Enter, with a timeout; give up with a notice rather than inject over held keys) → write clipboard → `SetForegroundWindow(target)` → check foreground and focus HWND → `SendInput` right away (send all injected events in one `SendInput` array so nothing interleaves) → check foreground again after; if it changed, count it as suspect and keep the journal. (c) Gate test: Ctrl+Enter-to-send setting in Telegram, and typing immediately after the hotkey.

## Finding 5: Replace checks only the HWND, not the selection. Single-HWND chat apps and editors paste into a different conversation or region.
- **Severity:** High
- **Location:** Phase 3, section "Risk Assessment"; Phase 8, section "Edge-case matrix" (User switches app while streaming)
- **Flaw:** "Verified" here means `foreground == target.hwnd`. Telegram, Zalo, Chrome (tabs), VS Code (editors) and Outlook (reading pane) each host many documents or conversations in **one** HWND. Even inside the same document, any user click moves or clears the selection. HWNDs can also be recycled after a target closes. Nothing compares the selection at Replace time with the captured text.
- **Failure scenario:** The user selects a message draft to contact A in Telegram and runs "Formal". While it streams they switch to the chat with contact B and start typing. Back in the popup they press Enter. The HWND matches, so the rewritten private text lands in B's chat. That is a privacy leak to the wrong recipient. In Word, the user clicks elsewhere mid-stream, and Replace puts a paragraph in the middle of a sentence with the original paragraph left in place.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:72` — "target stored by HWND; phase 2 verify logic handles it"
  - `plans/261021-1640-askanywhere-windows-v1/phase-08-hardening-and-release.md:32` — "User switches app while streaming | Replace returns to original HWND, verified"
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:77` — "Some apps lose selection when deactivated → … Replace degrades to Insert-at-caret" (the degrade is a record-in-matrix note, not a runtime check)
- **Suggested fix:** Store `TargetWindow` plus a selection fingerprint (hash and length of the captured text, the UIA element RuntimeId when available, and the HWND creation time/PID to catch HWND reuse). Before Replace: re-read the selection through UIA (cheap) and compare. If it doesn't match, or can't be verified while the user left the target during the session, **downgrade to Copy plus a notice** rather than pasting. For UIA captures, keep the `ITextRangeProvider` and call `Select()` to restore the exact range before pasting. Add a matrix row: "chat switched mid-stream in Telegram/Zalo → no paste".

## Finding 6: Snapshot and Ctrl+C capture block on delayed rendering, check the cap after rendering, and accept any clipboard change as "the selection".
- **Severity:** High
- **Location:** Phase 2, section "Capture order" step 2 and "Key mechanics" (Clipboard snapshot)
- **Flaw:**
  1. Snapshotting "all formats" calls `GetClipboardData` on each one. For delayed-rendered formats (Excel, Word, Office copies, rich browser copies) that sends a synchronous `WM_RENDERFORMAT` to the owner. A large Excel range renders dozens of formats (BIFF12, XML Spreadsheet, RTF, HTML, EMF, bitmap) taking seconds and hundreds of MB, *before* the 64 MB cap can trip. If the owner is hung, our thread blocks. All of this sits on the hotkey→popup critical path.
  2. "Wait for the sequence number to change" accepts *any* change. A Ditto re-write, a KeePass/Bitwarden auto-clear timer, Teams or a remote clipboard sync, or the source app's `EmptyClipboard` followed later by `SetClipboardData` can all bump it. We then read text that isn't the selection, or read during the window between `EmptyClipboard` and the data being set.
  3. "Snapshot incomplete" is never defined. Registered and private formats can hold non-HGLOBAL handles (GDI objects, `CF_OWNERDISPLAY`, OLE `IStream`-backed FileContents from Outlook or Explorer virtual files). Calling `GlobalSize`/`GlobalLock` on those returns garbage or fails silently, and the "byte-identical" restore turns out partial.
  4. Restore unconditionally retakes ownership even when Ctrl+C timed out (nothing changed). That pointlessly ends Excel's cut/copy mode ("marching ants") and turns delayed-render data into static data.
- **Failure scenario:** The user has 200k Excel cells copied, selects a sentence in Outlook and presses the hotkey. The snapshot renders every Excel format: 3 s freeze, 400 MB spike, then `ClipboardTooLarge`. That breaks the 200 ms target and the core RAM limit, and the user sees "couldn't read" for a simple sentence. Or KeePass clears the clipboard 12 s after the user copied a password, landing inside our 400 ms window. The sequence bump is taken as "copy done", we read an empty or foreign clipboard, and the session runs on the wrong input (Empty → ask-anything, or a clipboard manager's re-written entry sent to the LLM).
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:29` — "snapshot all formats → … `SendInput Ctrl+C` → wait `GetClipboardSequenceNumber` change (timeout 400 ms) → read `CF_UNICODETEXT` → restore snapshot"
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:33` — "copy HGLOBAL bytes … Cap total 64 MB. **Snapshot incomplete/over cap → do not use clipboard fallback**" (cap checked post-render; "incomplete" undefined)
  - `plans/reports/brainstorm-261021-1640-askanywhere-architecture-report.md:49` — "delayed-rendered formats (large Excel copies) need size cap + notice" (known risk, no mechanism in the phase)
- **Suggested fix:** Run the snapshot on a worker thread with a deadline. Before rendering, estimate size per format and skip/abort on known-heavy owners. When the owner is hung (`IsHungAppWindow(GetClipboardOwner())`), abort to `Unsupported`. Define "incomplete" by a whitelist: only standard HGLOBAL formats plus the documented handle types (DIB, ENHMETAFILE, HDROP); any other non-HGLOBAL format → incomplete. After Ctrl+C, require the clipboard owner (`GetClipboardOwner()`'s PID) to equal `target.pid` and `CF_UNICODETEXT` to be present, otherwise treat it as foreign and re-wait. Skip the restore when the sequence number never changed.

## Finding 7: Cutting off the UIA worker after 50 ms doesn't stop the hung COM call. The worker stays stuck and late results can leak into the next session.
- **Severity:** High
- **Location:** Phase 2, section "Capture order" step 1; Implementation step 5
- **Flaw:** The 50 ms timeout is on the *caller's* wait. The cross-process UIA call keeps blocking the "dedicated" worker, often for seconds; UIA's default timeouts are long. With one dedicated worker, every later capture queues behind the hung call, so UIA is effectively off for the whole session. Results are not tagged by request, so a late reply for app A can complete request B. `IUIAutomation2::ConnectionTimeout`/`TransactionTimeout` aren't mentioned. The plan also never says whether a UIA `Empty` (degenerate range, common in Chromium/Electron or when the focused element isn't the one holding the selection) should be trusted or should fall through to the clipboard.
- **Failure scenario:** VS Code is hung on an extension and the hotkey's UIA call blocks 20 s. The user switches to Notepad and presses the hotkey. That request is queued behind the hung one and times out, so we fall back to the clipboard. Then the VS Code reply arrives and, without request IDs, gets delivered as Notepad's selection. Wrong text goes to the LLM, and Replace overwrites Notepad's selection with a rewrite of VS Code code. In Chrome, UIA returns an empty selection for a contenteditable that does have text selected. If Empty is trusted, the user gets ask-anything mode with Replace hidden.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:28` — "UIA on dedicated MTA COM worker thread … hard timeout ~50 ms (never on UI thread — UIA can hang on unresponsive apps)"
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:22` — "`Selected(SensitiveText) | Empty | Unsupported(reason)`" (no rule for UIA-Empty → fallback)
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:56` — "UIA worker thread + capture with timeout." (no cancellation, replacement or ID design)
- **Suggested fix:** Tag every request with a monotonic ID and throw away mismatched or late replies. If the worker is still busy past its deadline, abandon it (detach it, mark it poisoned, cap abandoned threads at about 2) and start a fresh MTA worker. Mark the hung PID as UIA-skip for 60 s. Set `ConnectionTimeout`/`TransactionTimeout` to roughly 200 ms. Rule: UIA `Empty` → still try clipboard unless the per-app rule says `uia_only`. Only `Selected` with non-empty text skips the fallback.

## Finding 8: The session state machine is missing re-entry, cancel and failure transitions, and the phases contradict each other on hotkey and blur semantics.
- **Severity:** High
- **Location:** Phase 3, section "Architecture" (session); Phase 2 "Hotkey"; Phase 5 "Click-outside"; Phase 6 "Per-command hotkeys"; Phase 8 "Edge-case matrix"
- **Flaw:** The machine is written as one happy path, `Idle → Capturing → Ready → Streaming → Done|Error|Stopped → Applying → Idle`. Traced gaps:
  - Applying failure (`TargetUnavailable`, verify failed, selection mismatch from F5) has no `Applying → Done/Error` edge.
  - Hotkey during `Capturing`/`Applying`: phase 2 says the second press closes the popup, phase 8 says it is ignored.
  - Hotkey during `Streaming` closes the popup, but it isn't stated whether the HTTP stream is cancelled (it keeps billing tokens) or what happens to the partial result.
  - A per-command hotkey (phase 6) during an active session collides with "one session at a time".
  - Click-outside close on blur destroys the session exactly when phase 8 expects "user switches app while streaming → Replace later".
  - Esc in `Capturing` is undefined.
  - `Retry` from phase 4 `Error{partial}` isn't in the machine.
- **Failure scenario:** With click-outside on (a phase 5 setting), the user alt-tabs to check something while the answer streams. Blur closes the popup and the session and conversation are discarded, so the phase 8 flow can't happen. Or: the user presses the hotkey during Applying (300 ms wait) because "nothing happened". Under phase 2 semantics that closes the popup and could drop the in-flight restore (see F1).
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:20` — "`Idle → Capturing → Ready → Streaming → Done|Error|Stopped → Applying → Idle`; one session at a time"
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:40` — "pressing again while open closes"
  - `plans/261021-1640-askanywhere-windows-v1/phase-08-hardening-and-release.md:36` — "Hotkey pressed during capture/paste | ignored (debounced)"
  - `plans/261021-1640-askanywhere-windows-v1/phase-05-commands-and-settings.md:30` — "popup `blur` → close if setting on (ignore blur during capture/paste handoff)"
  - `plans/261021-1640-askanywhere-windows-v1/phase-06-context-and-per-app-rules.md:21` — "Per-command hotkeys: open popup directly into streaming state"
  - `plans/261021-1640-askanywhere-windows-v1/phase-04-providers-and-secrets.md:42` — "state `Error{partial}`; Retry re-sends same request" (not in phase 3 machine)
- **Suggested fix:** Write a full transition table in phase 3: every state × {hotkey, per-command hotkey, Esc, blur, apply-ok, apply-fail, stream-error, retry, panic} → next state plus side effects (cancel token fired, journal flushed). Rules: `Capturing`/`Applying` are non-interruptible (input queued or ignored, restore always completes). Hotkey or close during `Streaming` cancels the HTTP request. Blur only *hides* during Streaming/Done when a target is stored, and the session survives until explicit close or a new capture. Property-test the machine (random event sequences never reach an undefined state and always return to `Idle`).

## Finding 9: The "never-crash" boundary only handles Rust panics on unwinding paths. FFI callbacks, poisoned locks, stuck sessions, WebView2 process failure and OS lifecycle events are uncovered.
- **Severity:** High
- **Location:** Phase 8, sections "Architecture" (Panic boundary) and Implementation step 1; Phase 2 "WebView2 memory"
- **Flaw:**
  1. From Rust 1.81 on, a panic that unwinds out of an `extern "system"` function aborts. That covers WndProcs, `WM_RENDERFORMAT`/clipboard-owner window procs (needed for F2), hook procs, COM/WinRT callbacks (UIA, `Clipboard.GetHistoryItemsAsync` from phase 2 `:35`). `catch_unwind` "at boundary" can't help unless every callback body is wrapped.
  2. After a panic is caught, a `std::sync::Mutex` in app/session state is poisoned. Every later `.lock().unwrap()` panics, so the whole app fails step by step even though the process stays up.
  3. A panic inside a tokio session task is swallowed into a `JoinError`. The state machine stays in `Streaming`/`Applying`, and with "ignored (debounced)" the hotkey is dead until restart.
  4. Showing a toast from inside `set_hook` calls into Tauri on whatever thread panicked, possibly while that thread holds the lock the toast needs → deadlock.
  5. WebView2 browser/renderer process failure (`ProcessFailed`), a runtime update, or `TrySuspend` not resuming leaves a blank popup for the rest of a long-running tray session. Rust sees no panic.
  6. Sleep/resume, Win+L/secure desktop (`SendInput` blocked), fast user switching and RDP reconnects are absent from the edge-case matrix.
  7. The fault-injection test only proves the process survives. It doesn't prove the clipboard was restored or the session reset, so it doesn't actually test the behavior that matters.
- **Failure scenario:** A panic in the clipboard-owner WndProc during paste aborts the process with the payload on the clipboard (F1 data loss). Or the session task panics during Applying, the state stays `Applying`, every later hotkey is "debounced", and the tray app looks alive but does nothing. Or the WebView2 renderer crashes overnight. The next morning the hotkey still captures (clipboard dance runs) and shows an empty white popup.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-08-hardening-and-release.md:20` — "`std::panic::set_hook` logs location only … + toast; platform calls and IPC handlers wrapped with `catch_unwind` at boundary"
  - `plans/261021-1640-askanywhere-windows-v1/phase-08-hardening-and-release.md:48` — "forced panic in a platform call → app survives" (survival only)
  - `plans/261021-1640-askanywhere-windows-v1/phase-01-foundation-scaffold.md:40` — "keep `panic=unwind` so boundary panics can be caught" (does not apply to `extern "system"` frames)
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:39` — "Compare with/without, also `TrySuspend`" (no resume-failure or `ProcessFailed` handling anywhere)
  - `plans/261021-1640-askanywhere-windows-v1/phase-08-hardening-and-release.md:26` to `:36` — edge-case matrix has no sleep/resume, lock screen, RDP or WebView2-crash rows
- **Suggested fix:** Add an `ffi_guard!` macro that wraps every `extern "system"` body in `catch_unwind` and returns a safe default. Use `parking_lot` (non-poisoning) locks, or reset on poison. Run the session under a supervisor: on task panic or `JoinError`, force the `Applying → restore → Idle` cleanup. The panic hook only logs and posts a message to the main loop; no Tauri calls from inside it. Handle `ProcessFailed` and run an IPC heartbeat on popup show (ping, ~150 ms timeout → recreate webview). If the UI is not alive, *don't capture*. Add matrix rows for sleep/resume mid-stream, Win+L during Applying, RDP disconnect/reconnect, and a WebView2 renderer kill. Extend the fault test to assert clipboard byte-identity and the state back at `Idle`.

## Finding 10: Settings and history persistence can lose user data: lost updates, corrupt-or-downgrade falling back to defaults that then overwrite, and non-atomic history compaction.
- **Severity:** Medium
- **Location:** Phase 5, section "Architecture" (settings.json write/load); Phase 4 "ArcSwap"; Phase 7 "History"
- **Flaw:**
  1. Several writers (settings window, onboarding, import, per-app editor, history toggle, phase 6 picker) each do read-modify-write from their own `ArcSwap` snapshot. Nothing serializes them, so the last write wins and the others' edits disappear.
  2. Temp then `rename` has no `FlushFileBuffers`. After a power loss, NTFS can leave the file zero-length or garbage. `rename` (MoveFileEx REPLACE_EXISTING) fails with sharing violations when Defender, the indexer, or a OneDrive/roaming-profile sync on `%APPDATA%` has the file open; no retry or error path is specified.
  3. Corrupt load falls back to defaults in memory. The next ordinary save then *overwrites* `settings.json` with defaults: custom commands and per-app rules are gone, kept only in a `.corrupt` file the user won't find.
  4. Downgrade after a bad update: when `schema_version` is newer than the app knows, the file is treated as corrupt and replaced the same way.
  5. Rewriting `history.jsonl` for "compact on overflow" has no atomicity rule. A crash mid-compaction truncates the history.
- **Failure scenario:** The user edits a custom command in Settings while onboarding or an import also saves. One snapshot overwrites the other and the command is lost. Or the laptop loses power during a save, settings.json ends up zero bytes, the app starts with defaults, the user changes the theme, and that save permanently replaces 30 custom commands with defaults.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-05-commands-and-settings.md:25` — "serialize → temp file → `rename` (atomic). Load failure → copy to `settings.corrupt-<ts>.json`, use defaults, show notice."
  - `plans/261021-1640-askanywhere-windows-v1/phase-04-providers-and-secrets.md:26` — "Settings held in `ArcSwap<Settings>`; each request snapshots current config" (no single-writer rule for mutations)
  - `plans/261021-1640-askanywhere-windows-v1/phase-07-product-shell.md:27` — "append-only, cap 1000 entries (compact on overflow)" (compaction method unspecified)
- **Suggested fix:** Use a single settings-writer actor (an mpsc channel of mutation closures, applied to the latest state, then `ArcSwap::store` and persist). Persist as write temp → `FlushFileBuffers` → `MoveFileExW(REPLACE_EXISTING|WRITE_THROUGH)` with retry/backoff, and keep a `settings.bak` of the previous good copy. On load failure, try `.bak` first. In defaults-fallback or newer-schema mode, enter **read-only mode** (no autosave until the user explicitly confirms "reset"). History compaction uses the same temp → flush → rename pattern.

---

## Additional notes (lower severity, included for completeness)
- Caret positioning: `GetGUIThreadInfo.rcCaret` is in **client coordinates of `hwndCaret`** (it needs `ClientToScreen`). For DPI-unaware or system-aware targets it is also in virtualized logical units, so a conversion like `LogicalToPhysicalPointForPerMonitorDPI` is needed. Moving the popup to a monitor with a different DPI fires `WM_DPICHANGED` and a resize *after* clamping, so it can end up partly off-screen. The plan's line doesn't cover this: `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:38` — "`GetGUIThreadInfo.rcCaret` → … Clamp to `MonitorFromPoint` work area". Fix: convert coordinates explicitly, clamp after the DPI-change resize, and test with a DPI-unaware target (e.g. a legacy Win32 app).
- Win+V history deletion (`phase-02-spike-gate-capture-paste-perf.md:35`): picking the history item "to delete" by content or recency can remove the *user's* own entry if they copied the same text recently, or if a race reorders entries. Match on timestamp window plus content hash, and drop the feature if it can't be done reliably.

## Unresolved questions
1. Product intent when a restorable snapshot can't be taken at paste time (over cap or incomplete): refuse to paste, or paste and warn? It affects F1 and F3.
2. Should a session survive popup blur or hide (needed for "switch app mid-stream → Replace later"), or is click-outside meant to destroy it?
3. Is delayed-rendering-based paste confirmation acceptable for the phase 2 gate scope, or deferred? Without it, F2 stays a data-corruption risk under load.

Status: DONE
Summary: 10 failure-mode findings (3 Critical, 6 High, 1 Medium). The biggest gaps are clipboard data loss on crash/verify-fail, the time-based clipboard restore racing lazy paste, focus/keystroke leakage into the target, and an incomplete session state machine and panic boundary.
