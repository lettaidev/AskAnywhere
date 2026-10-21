# Red Team Review: Scope & Complexity Critic + Contract Verifier

- Plan: `plans/261021-1640-askanywhere-windows-v1/`
- Reviewer persona: YAGNI enforcer; interface contract verification across phases
- Date: 2026-10-21
- Scope: plan.md + phases 01–08 + brainstorm report (all read fully)
- User-locked decisions (Tauri 2 + Rust, Ctrl+Alt+Space, spike gate → Win v1, portable core, signing pre-release) are not attacked as such; only their implementation in the plan.

---

## Finding 1: Spike gate is a 5-day mini-product that mixes two unrelated decisions and has no "capture fails" outcome

- **Severity:** Critical
- **Location:** Phase 2, sections "Overview", "Key mechanics to get right", "Implementation Steps", "Success Criteria (gate)"
- **Flaw:** The gate decision is only about the UI stack (Tauri vs Slint: RAM, latency, IME). Capture/paste work is platform code the plan itself says is reused whatever the outcome. Yet Phase 2 requires production-grade capture/paste before the gate can be decided. It also packs in gold plating no gate decision needs: CF_ENHMETAFILE deep copy, WinRT Win+V history deletion research, WebView2 TrySuspend comparisons, per-monitor DPI clamping, a Win10+Win11 matrix of 13 app variants, and 4 IMEs. Worse, the decision options only cover UI outcomes. If capture/paste fails in one of the 8 apps (the real product-killing risk, brainstorm "Capture/paste = the product"), no branch is defined.
- **Failure scenario:** Day 5 arrives with UIA worker, EMF, Win+V and DPI half-done. The gate is either "passed" on partial evidence or slips 1–2 weeks. Or Zalo/Telegram (Electron/Qt) lose the selection on deactivate, the criterion "works in all 8 target apps" fails, and the plan has no rule for that. The dev keeps going by default, so the gate gates nothing.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:13` "Build the real (not throwaway) Windows capture/paste/popup path"
  - `phase-02-spike-gate-capture-paste-perf.md:33` "copy `CF_ENHMETAFILE` via `CopyEnhMetaFile`. Cap total 64 MB"
  - `phase-02-spike-gate-capture-paste-perf.md:35` "Investigate WinRT `Clipboard.GetHistoryItemsAsync` + `DeleteItemFromHistory`"
  - `phase-02-spike-gate-capture-paste-perf.md:39` "Compare with/without, also `TrySuspend`"
  - `phase-02-spike-gate-capture-paste-perf.md:60` "Run matrix on Win11 + Win10 22H2 ... Outlook (classic + new) ... Windows Terminal ... Google Docs ... elevated Notepad"
  - `phase-02-spike-gate-capture-paste-perf.md:67` "Clipboard restore byte-identical for text/HTML/DIB/HDROP in all 8 apps" (4 formats × 8 apps × 2 OS = 64 byte-compare runs, on top of all the implementation)
  - `phase-02-spike-gate-capture-paste-perf.md:72` "Decision recorded: **continue** ... / **tune** / **swap UI to Slint**" (no capture-failure outcome)
  - `phase-02-spike-gate-capture-paste-perf.md:78` "Gate fail → swap UI only; all platform code here is reused." (shows that capture work does not inform the UI decision)
  - `plan.md:52` "| 2 | Spike gate ... | 1 | 5d |"
- **Suggested fix:** Split the gate into two timeboxed checks.
  - (a) UI-stack gate, 1.5d: empty Tauri popup, non-activating show, LOW memory level, RAM/latency/IME measurement. Decide continue/tune/Slint.
  - (b) Capture feasibility gate, 2–3d: Ctrl+C/Ctrl+V with text-only snapshot (CF_UNICODETEXT + HTML), held-modifier release, foreground verify, in the 8 apps on Win11 only. Add an explicit outcome "app X fails → drop from v1 matrix / per-app degrade / stop project".
  - Move EMF, Win+V deletion, TrySuspend, DPI clamping, the Win10 pass, Terminal/Google Docs/elevated cases and full-format byte-compare into Phase 3 hardening or Phase 8.
  - Timebox "tune" (e.g., 2d max), then force a decision.

## Finding 2: Settings persistence is consumed in Phases 3 and 4 but only created in Phase 5

- **Severity:** Critical
- **Location:** Phase 3 "Architecture", "Related Code Files"; Phase 4 "Architecture", "Implementation Steps"; Phase 5 "Architecture"
- **Flaw:** Phase 3 stores provider config in "settings JSON". Phase 4 holds `ArcSwap<Settings>`, adds provider CRUD IPC, a global default provider and per-command model overrides. But the `Settings` struct, store, atomic write and command schema (`model override` field) are first created in Phase 5. No Phase 3 or 4 Related Code Files entry creates any settings file. So the plan forces either an undeclared ad-hoc persistence layer in Phase 3 (rebuilt in Phase 5) or Phase 5 work leaking unplanned into Phase 3/4. Phase 4 step 5 also resolves a per-command override on a command struct (Phase 3 `builtin_commands.rs`) that has no such field until Phase 5, and Phase 4 does not list `builtin_commands.rs`.
- **Failure scenario:** Phase 3 ships a quick `serde_json::to_writer` without atomic rename. Phase 4 grows it with providers and a default provider. Phase 5 then "creates" `settings_schema.rs`/`settings_store.rs` and must migrate the ad-hoc file shape, which is the only real reason anyone will need `settings_migrations.rs`. Estimates for 3/4 are low because the hidden work is not counted.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:26` "Minimal provider config: settings JSON entry (base URL, model) + key in Windows Credential Manager"
  - `phase-03-core-loop.md:41-46` Related Code Files: no `settings*` file listed
  - `plans/261021-1640-askanywhere-windows-v1/phase-04-providers-and-secrets.md:26` "Settings held in `ArcSwap<Settings>`; each request snapshots current config"
  - `phase-04-providers-and-secrets.md:34` "`provider_commands.rs` (list/add/update/delete provider ...)" (persists N providers, but there is no store)
  - `phase-04-providers-and-secrets.md:41` "Per-command model resolution: command override → global default provider/model." (field not yet in schema; `builtin_commands.rs` not in Phase 4 Modify list at :31-32)
  - `plans/261021-1640-askanywhere-windows-v1/phase-05-commands-and-settings.md:33` "Create: `crates/askanywhere-core/src/settings/{mod.rs,settings_schema.rs,settings_store.rs,...}`"
  - `phase-05-commands-and-settings.md:17` "fields name, emoji, instruction, default action ..., model override"
- **Suggested fix:** Move `settings_schema.rs` + `settings_store.rs` (atomic write + corrupt-file fallback, ~1d) into Phase 3 as Create, including the command struct with `model_override: Option<CommandModelRef>`. Phases 4–7 then list `settings_schema.rs` as Modify when they add fields. Phase 5 becomes "Settings UI + command CRUD + import/export" only.

## Finding 3: The `ChatProvider` trait cannot back the Phase 4 registry; the trait layer for 3 known adapters is premature

- **Severity:** High
- **Location:** Phase 3 "Architecture" (providers); Phase 4 "Architecture", "Related Code Files"; Phase 3 secrets_store
- **Flaw:**
  - Phase 3 declares `async fn stream(...) -> impl Stream<...>`. A trait with `async fn` or return-position `impl Trait` is not dyn-compatible in Rust, so `Box<dyn ChatProvider>` is impossible. Phase 4 needs exactly that: a `provider_registry.rs` holding N user-configured providers of mixed kinds, chosen at runtime per command. The contract either has to be rewritten in Phase 4 (unlisted signature change, plus `async_trait`/boxed streams) or the registry becomes a hand-written enum anyway.
  - The provider family set is closed (3 kinds) and lives in one crate, so a `ProviderKind` enum with `match` dispatch is simpler and needs no trait at all.
  - The same premature pattern appears in `secrets_store.rs`: a core trait + platform impl wraps `keyring`, which is already cross-platform (brainstorm line 81).
  - Phase 4 moves from a single key to per-provider keys plus delete-key, but lists neither `secrets_store.rs` nor `keyring_secrets_store.rs` as modified.
- **Failure scenario:** Phase 4 day 1 is spent fighting trait-object errors and retrofitting `Pin<Box<dyn Stream + Send>>` through session code written in Phase 3. Per-provider credential naming (`askanywhere/<provider_id>`) is invented ad hoc in `provider_commands.rs`. A deleted provider then leaves an orphan key in Credential Manager.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:22` "`trait ChatProvider { async fn stream(&self, req, cancel) -> impl Stream<Item=Result<Delta, ProviderError>> }`"
  - `plans/261021-1640-askanywhere-windows-v1/phase-04-providers-and-secrets.md:20` "`ChatProvider` trait (from phase 3) + `list_models()` + `test_connection()`"
  - `phase-04-providers-and-secrets.md:30` "Create: ... `provider_registry.rs`" (needs heterogeneous runtime dispatch)
  - `phase-03-core-loop.md:43` "`secrets_store.rs` (trait) ; `crates/askanywhere-platform/src/keyring_secrets_store.rs` (impl via `keyring`)"
  - `phase-04-providers-and-secrets.md:31-34` Modify/Create list: no `secrets_store.rs` / `keyring_secrets_store.rs`, despite "set/delete key" at :34
- **Suggested fix:**
  - Replace the trait with `enum Provider { OpenAiCompat(..), Anthropic(..), Gemini(..) }`, each method returning `BoxStream<'static, Result<Delta, ProviderError>>`. If a trait is still wanted, declare it dyn-safe in Phase 3 (`fn stream(&self, ..) -> BoxStream<..>`) so Phase 4 does not change the signature.
  - Drop the `SecretsStore` trait. Call `keyring` from core directly (it is portable), behind one module with `key_entry(provider_id)`.
  - Add `secrets` to the Phase 4 Modify list, with "delete provider ⇒ delete key".

## Finding 4: Phase 4 owns no UI; the provider form has no host window and is built three times; i18n is needed 3 phases before it exists

- **Severity:** High
- **Location:** Phase 3 step 11; Phase 4 "Related Code Files", "Success Criteria"; Phase 5 "Architecture"; Phase 7 onboarding/i18n
- **Flaw:**
  - Phase 3 builds a "small AI provider form", but no UI file for it is listed, and the only window that exists is the popup. The settings window comes in Phase 5.
  - Phase 4 adds N providers, Test connection, model listing, 8 error classes "with correct vi/en message" and a Retry action. Yet it lists zero `ui/` files and no IPC change for `retry`, which is absent from the Phase 3 IPC contract.
  - Phase 5 says the AI tab "reuses provider form from phase 3/4", but Phase 4 never built a form.
  - Phase 7 builds `provider-step.svelte`, a third provider form, with no shared component named.
  - vi/en messages are required in Phase 4, stubbed in Phase 5, then built in Phase 7, which "extracts all existing UI strings". That is a rework pass over every component written in Phases 3–6.
- **Failure scenario:** The Phase 4 success criteria cannot be demonstrated, because there is no screen for adding a second provider or seeing a localized error. The work silently spills into Phase 5's 6d. The provider form is written inline in the popup (Phase 3), again in the AI tab (Phase 5) and again in onboarding (Phase 7), so validation and `hasKey` handling diverge. Phase 7 step 1 then touches ~20 Svelte files to swap literals for `t()`.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:59` "Minimal provider form + keyring storage." vs `phase-03-core-loop.md:45` (UI create list: popup components only, no form file)
  - `phase-03-core-loop.md:25` IPC "`run_command`, `send_prompt`, `stop`, `regenerate`, `follow_up`, `apply(action)`, `close_popup`" (no `retry`)
  - `plans/261021-1640-askanywhere-windows-v1/phase-04-providers-and-secrets.md:42` "Retry re-sends same request" and `:49` "Each error class shows correct vi/en message"; `:29-34` (no `ui/` file, no `session_commands.rs` modify)
  - `plans/261021-1640-askanywhere-windows-v1/phase-05-commands-and-settings.md:28` "reuses provider form from phase 3/4"; `:47` "stub vi/en dictionaries now"
  - `plans/261021-1640-askanywhere-windows-v1/phase-07-product-shell.md:34` "`provider-step.svelte`"; `:40` "i18n store + extract all existing UI strings"
- **Suggested fix:**
  - Create `ui/src/lib/i18n/` (the `t()` store + vi/en JSON) in Phase 3. The plan itself says it is "tiny ... no library" (`phase-07-product-shell.md:28`).
  - Create one `ui/src/lib/provider-form.svelte` in Phase 4 (hosted in a minimal settings window created then) and reuse it in the Phase 5 AI tab and the Phase 7 onboarding.
  - Add the `retry` IPC command and changes to `result-actions.svelte`/`response-view.svelte` to the Phase 4 files.

## Finding 5: "Phases 6 and 7 can overlap (disjoint files)" is false; Phase 7 consumes Phase 6 artifacts without a dependency

- **Severity:** High
- **Location:** plan.md "Phases" table; Phase 7 frontmatter, "Architecture", "Related Code Files"
- **Flaw:** Phase 7 depends only on [4,5], but:
  - It modifies `privacy-tab.svelte`, which Phase 6 creates.
  - History entries carry `app_friendly_name`, which comes from Phase 6 `AppIdentity`.
  - Pause must unregister "all hotkeys", including Phase 6 per-command hotkeys, but Phase 7 does not list `hotkey_manager.rs`.
  - Writing history requires a hook in `session.rs`, which is not listed.
  - Tray menu rebuild on language change and the history window need IPC, but no IPC file is listed.
- **Failure scenario:** Phase 7 is started after 5 per the plan. `privacy-tab.svelte` does not exist, and the history schema has no friendly name, so the dev invents a second identity lookup or a placeholder. Pause is implemented in `pause_state.rs` against the global hotkey only, so per-command hotkeys keep firing while "Paused". That is a privacy-visible bug: the user paused, yet a per-command hotkey still captures and sends text.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/plan.md:57` "| 7 | Product shell | 4, 5 | 6d |" and `plan.md:60` "Phases 6 and 7 can overlap once 5 lands (disjoint files)."
  - `plans/261021-1640-askanywhere-windows-v1/phase-06-context-and-per-app-rules.md:39` "Create: `ui/src/settings/{per-app-tab.svelte,app-rule-editor.svelte,privacy-tab.svelte,...}`"
  - `plans/261021-1640-askanywhere-windows-v1/phase-07-product-shell.md:36` "Modify: `ui/src/settings/{general-tab.svelte,privacy-tab.svelte}`"
  - `phase-07-product-shell.md:27` "entry `{ts, app_friendly_name, command_id, input, output}`" vs `phase-06-context-and-per-app-rules.md:26` "`AppIdentity { exe_name, friendly_name }`"
  - `phase-07-product-shell.md:17` "Paused → all hotkeys unregistered" vs `phase-07-product-shell.md:32` (creates `pause_state.rs`; no `hotkey_manager.rs`, no `session.rs`, no `ipc/*`) and `phase-06-context-and-per-app-rules.md:38` "Modify: `src-tauri/src/hotkey_manager.rs` (per-command hotkeys)"
- **Suggested fix:** Set Phase 7 `dependencies: [4, 5, 6]`, or move `privacy-tab.svelte` creation and the `AppIdentity` friendly name into Phase 5/3. Add `hotkey_manager.rs` (`unregister_all/restore_all`), `session.rs` (history append) and `ipc/history_commands.rs` to the Phase 7 files. Delete the "can overlap" line, since a single developer gains nothing from it anyway.

## Finding 6: No MVP / private-beta cut line; updater, crash safety and blocklist come after the point where testers need them; no contingency

- **Severity:** High
- **Location:** plan.md "Locked decisions", "Phases"; Phase 6 blocklist; Phase 7 updater/onboarding; Phase 8 panic boundary
- **Flaw:**
  - The plan mentions a "private beta" but never defines when it ships or what it contains. The only exit is "v1 done" after 44 days.
  - The pieces a beta needs are scheduled last:
    - The updater (Phase 7) is how beta testers get fixes.
    - The panic boundary (Phase 8) is what stops a platform crash from killing the tray app.
    - The default password-manager blocklist (Phase 6) is a privacy floor that costs about 0.5d as a hardcoded list.
    - Onboarding (Phase 7) is how a non-developer configures a key at all.
  - The 44d estimate has no buffer for the gate's "tune" or "swap UI to Slint" outcomes. A Slint swap would invalidate every Svelte deliverable in Phases 3–7.
  - Phase 8 packs external-lead-time work (cert procurement, Defender submission) and fixes for a 10-row edge matrix into 7d.
- **Failure scenario:** Real-user feedback arrives only after ~9 weeks, so capture issues in Zalo/Outlook surface in Phase 8, when there is no time left. If a beta is pushed out earlier anyway (e.g., after Phase 4):
  - There is no update channel, so testers must reinstall manually.
  - A panic in COM/UIA code kills the app.
  - Pressing the hotkey in KeePass sends a password to a cloud API.
  The Slint branch has no re-plan at all.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/plan.md:30` "Signed builds before public release; unsigned only for private beta." (beta referenced, never scheduled)
  - `plan.md:58-60` "| 8 | Hardening and release | all | 7d |" / "Total ≈ 44 dev-days" (no buffer row)
  - `plans/261021-1640-askanywhere-windows-v1/phase-07-product-shell.md:29` updater in Phase 7; `phase-07-product-shell.md:18` onboarding in Phase 7
  - `plans/261021-1640-askanywhere-windows-v1/phase-08-hardening-and-release.md:20` panic boundary in Phase 8
  - `plans/261021-1640-askanywhere-windows-v1/phase-06-context-and-per-app-rules.md:20` "Blocklist defaults: KeePass, KeePassXC, 1Password, Bitwarden ..."
  - `phase-02-spike-gate-capture-paste-perf.md:72` "swap UI to Slint" (no estimate impact stated anywhere)
- **Suggested fix:**
  - Define **Beta-0** at the end of Phase 4 (about day 19). Scope: core loop, OpenAI-compat + Anthropic, settings store, a minimal provider form, a hardcoded password-manager blocklist, `set_hook` + `catch_unwind` at the IPC/platform boundary, and the updater (keypair + `latest.json`).
  - Move those last three items forward from Phases 6/7/8 (about 2d total).
  - Defer per-app rule UI, rich paste, per-command hotkeys, history and onboarding polish to post-Beta-0 phases.
  - Add an explicit 15–20% buffer (≈7d) and a "Slint outcome ⇒ re-plan Phases 3–7 UI" note.
  - Start cert procurement in Phase 1 as a non-dev task.

## Finding 7: Gold plating beyond spec (~5–7 dev-days of YAGNI)

- **Severity:** Medium
- **Location:** Phase 2 mechanics; Phase 3 Architecture/Risk; Phase 4 Architecture; Phase 5 Architecture; Phase 6 Architecture/Requirements; Phase 8 docs
- **Flaw:** Several items have no spec requirement and no current consumer:
  - **Migrations framework at schema v1.** No prior version exists, and Phase 5's own risk section says migrations are needed "only when renaming".
  - **`ArcSwap<Settings>`.** Settings are read once per hotkey press; `RwLock<Arc<Settings>>` is enough.
  - **Double throttling.** A 30 ms chunk coalescer in Rust plus a 60 ms markdown re-parse throttle in the UI, built before any measurement shows an IPC flood.
  - **UWP `ApplicationFrameHost` child-window resolution.** None of the 8 target apps is UWP: new Outlook is WebView2 `olk.exe`, and Zalo/Telegram/VS Code are Win32.
  - **Running-app picker window.** An exe-name text field, plus "add last foreground app", covers the need.
  - **Win+V history deletion research.** It deletes items from the user's own history that another process created, so it is invasive and could remove the wrong item.
  - **Special-casing `CF_ENHMETAFILE`.** A GDI-handle format needs `CopyEnhMetaFile`; text, HTML, DIB and HDROP cover the spec's "text/image/files/rich".
  - **Docs.** 5 skeleton docs in Phase 1, 4 more in Phase 8, plus two full user guides (vi and en) for a single-dev beta.
- **Failure scenario:** Each item looks small, but together they are about a week of work with no user-visible value. Each adds untested surface (migration code paths that never run, UWP lookup returning the wrong PID, Win+V deletion removing a user's own item). The 44d estimate then absorbs them by squeezing Phase 8 hardening, which is where the real risk lives.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-05-commands-and-settings.md:24` "`migrations.rs` stepwise upgrades" and `:40` "Schema + defaults + migrations framework (v1)" contradicted by `:57` "migrations only when renaming"
  - `plans/261021-1640-askanywhere-windows-v1/phase-04-providers-and-secrets.md:26` "`ArcSwap<Settings>`"
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:17` "chunks coalesced (~30 ms)" + `phase-03-core-loop.md:70` "re-parse throttled to ~60 ms"
  - `plans/261021-1640-askanywhere-windows-v1/phase-06-context-and-per-app-rules.md:26` "UWP: if `ApplicationFrameHost.exe`, resolve child `Windows.UI.Core.CoreWindow` owner process"
  - `phase-06-context-and-per-app-rules.md:39` "`running-app-picker.svelte`" + `:35` "`running_apps.rs`"
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:33,35` (EMF, Win+V deletion)
  - `plans/261021-1640-askanywhere-windows-v1/phase-08-hardening-and-release.md:43` "`docs/{deployment-guide.md,privacy-statement.md,user-guide-vi.md,user-guide-en.md}`"
- **Suggested fix:**
  - Cut: migrations (keep `schema_version` + serde defaults), ArcSwap, UWP resolution, running-app picker, Win+V deletion, EMF special case (snapshot it if the bytes are trivially copyable, otherwise treat it as non-restorable → skip the fallback).
  - Keep exactly one throttle, in the UI, and add the Rust coalescer only if measurement shows a problem.
  - Write one user guide (vi), and fold the privacy statement into the README.

## Finding 8: Duplicated work across phases (identity/elevation, newline table, spike_flow, popup-app, elevated notice)

- **Severity:** Medium
- **Location:** Phase 2 step 1 vs Phase 6 Architecture/Related Code Files; Phase 3 Insert below vs Phase 6; Phase 2 vs Phase 3 spike_flow; Phase 1 vs Phase 3 popup-app
- **Flaw:** The same logic is planned in several places:
  - **Process identity and elevation.** Phase 2 already implements both in `target_window.rs` (exe via `QueryFullProcessImageNameW`, elevation via `TokenElevation`). Phase 6 plans new `app_identity.rs` and `process_elevation.rs` with the same API calls.
  - **Newline key table.** Hardcoded in Phase 3, then "generalized" in Phase 6.
  - **`spike_flow.rs`.** Labeled "real (not throwaway)", yet deleted in Phase 3.
  - **`popup-app.svelte`.** "Create" in both Phase 1 and Phase 3.
  - **Elevated-app notice.** Expected in the Phase 2 matrix, implemented in Phase 6, retested in the Phase 8 matrix.
- **Failure scenario:** Two elevation/identity code paths drift. For example, `TargetWindow.elevated` (Phase 2) and `process_elevation` (Phase 6) disagree for a UWP or protected process: one blocks injection and the other doesn't. The Phase 3 hardcoded newline table survives next to the Phase 6 resolver, so Excel gets `Alt+Enter` from one and `Enter` from the other depending on the code path.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:52` "exe via `QueryFullProcessImageNameW`, elevation via `OpenProcessToken`/`TokenElevation`"
  - `plans/261021-1640-askanywhere-windows-v1/phase-06-context-and-per-app-rules.md:26` "exe via `QueryFullProcessImageNameW`" and `:35` "Create: `.../windows/{app_identity.rs,running_apps.rs,process_elevation.rs}`"
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:24` "minimal built-in app table ... (phase 6 generalizes)"
  - `phase-02-spike-gate-capture-paste-perf.md:13` "real (not throwaway)" vs `:46` "`spike_flow.rs` (... deleted/replaced in phase 3)" and `phase-03-core-loop.md:46` "Delete: `src-tauri/src/spike_flow.rs`"
  - `plans/261021-1640-askanywhere-windows-v1/phase-01-foundation-scaffold.md:31` creates `src/popup/popup-app.svelte`; `phase-03-core-loop.md:45` "Create: `ui/src/popup/{popup-app.svelte,...}`"
- **Suggested fix:**
  - Phase 6: Modify `target_window.rs` (add `friendly_name`) instead of creating `app_identity.rs`/`process_elevation.rs`.
  - Phase 3: put the newline key in the `app_rules` resolver from the start (a built-in presets map), so Phase 6 only adds user overrides and UI.
  - Name the Phase 2 orchestrator `src-tauri/src/hotkey_flow.rs`, evolved in place by Phase 3 rather than deleted.
  - Change Phase 3 `popup-app.svelte` to Modify.

## Finding 9: Platform trait contracts change in Phases 3 and 6 without the trait files being listed; there is no owner for UIA→clipboard orchestration

- **Severity:** Medium
- **Location:** Phase 2 "Architecture" (traits), "Related Code Files"; Phase 3 "Insert below"; Phase 6 "Related Code Files"
- **Flaw:**
  - `TextPaster::paste(target, payload: PastePayload, mode: PasteMode)` uses `PastePayload` and `PasteMode`, but neither type is defined anywhere.
  - Phase 3 Insert-below needs a new key sequence (collapse selection + per-app newline + paste), but lists no platform files (`paste.rs`, `clipboard_paste.rs`, `keyboard_input.rs`).
  - `TextCapture::capture(&self, target)` takes no strategy argument. Phase 6 adds a 4-value `capture_strategy` and edits only `clipboard_capture.rs`/`clipboard_paste.rs`. It does not touch the trait files `capture.rs`/`paste.rs`, the callers in `session.rs`/IPC, or whichever file sequences UIA → clipboard fallback. No phase ever lists that file.
  - Phase 6 also needs persisted rules and a per-command `hotkey` field, but does not list `settings_schema.rs`, `command_catalog.rs`, `settings-app.svelte` (registering the new tabs) or any IPC file for rules.
- **Consumer table:**

  | Contract | Declared | Consumer (unlisted change) |
  |---|---|---|
  | `TextPaster` / `PasteMode` | phase-02:23 | phase-03:24 (Insert below newline); phase-06:36 (rich payload) |
  | `TextCapture` (strategy) | phase-02:22 | phase-06:18, :36 |
  | `CaretLocator` | phase-02:24 | phase-08:35 (mixed DPI) |
  | `TargetWindow` | phase-02:25 | phase-06:26 (friendly name), phase-06:22 (elevation) |
  | Settings schema | phase-05:33 | phase-03:26, phase-04:26/:34/:41, phase-06:18/:29, phase-07:27 (none list `settings_schema.rs`) |
  | IPC session commands | phase-03:25 | phase-04:42 (retry), phase-06:21 (direct-stream), phase-07:27 (history) |
  | `hotkey_manager` | phase-05:36 | phase-06:38 (listed), phase-07:17 (not listed) |
  | `app_rules` | phase-06:33 | phase-03:24 (precedes, hardcoded), phase-07:27 (friendly name) |

- **Failure scenario:** The Phase 6 implementer changes `TextCapture` and `TextPaster` signatures mid-phase, breaking Phase 2/3 callers, tests and the future macOS impl. The per-app capture strategy ends up as `if exe == ...` branches inside `clipboard_capture.rs`, because the orchestration layer was never planned. That is exactly the platform/rule coupling the portable-core invariant forbids.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-02-spike-gate-capture-paste-perf.md:22-23` "`fn capture(&self, target: &TargetWindow) -> CaptureResult`" / "`fn paste(&self, target, payload: PastePayload, mode: PasteMode)`" (types never defined)
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:24` "Right arrow collapses selection + newline key + paste" vs `phase-03-core-loop.md:41-46` (no platform file listed)
  - `plans/261021-1640-askanywhere-windows-v1/phase-06-context-and-per-app-rules.md:36` "Modify: `.../windows/{clipboard_paste.rs,clipboard_capture.rs}` (rich payload, strategy param)" (no `capture.rs`/`paste.rs`/`uia_capture.rs`/`settings_schema.rs`)
  - `plans/261021-1640-askanywhere-windows-v1/plan.md:76` "Platform code only inside `askanywhere-platform`; core never imports `windows` crate."
- **Suggested fix:**
  - Phase 2 defines the full contract up front:
    - `enum PasteMode { Replace, InsertBelow { newline: NewlineKey }, AtCaret }`
    - `enum PastePayload { Plain(SensitiveText), Rich { html, plain } }`
    - `capture(&self, target, strategy: CaptureStrategy)`
  - Phase 2 also creates `windows/capture_orchestrator.rs` (UIA → clipboard sequencing).
  - Phase 6 lists `settings_schema.rs`, `command_catalog.rs`, `settings-app.svelte`, `ipc/settings_commands.rs` as Modify.

## Finding 10: Number-key contract (1–9) collides with custom commands, per-app pinning and free-prompt typing

- **Severity:** Medium
- **Location:** Phase 3 "Keymap"; Phase 5 "Success Criteria"; Phase 6 "Requirements" (pinned_commands)
- **Flaw:** Phase 3 binds keys 1–9 to commands 1–9 and ships exactly 9 built-ins, so every number key is taken. Phase 5 promises that a new custom command shows up "with correct number key", which is impossible without disabling or reordering a built-in. Phase 6 per-app `pinned_commands` reorder the list per app, so "3" means a different command in Outlook than in Notepad. "Run command N when input empty" also swallows the first character of any prompt that starts with a digit (e.g., "3 bullet points ...").
- **Failure scenario:**
  - A user adds a "Reply in Vietnamese formal" custom command. It sits at position 10 with no key, and the Phase 5 success criterion fails or gets quietly reinterpreted.
  - In Outlook, pressing "1" muscle-memory-runs "Draft email reply" instead of "Fix grammar".
  - The user types "5 ideas for…" and command 5 fires.
- **Evidence:**
  - `plans/261021-1640-askanywhere-windows-v1/phase-03-core-loop.md:32` "| 1–9 | run command N (when input empty) |"
  - `phase-03-core-loop.md:49` (9 built-ins enumerated)
  - `plans/261021-1640-askanywhere-windows-v1/phase-05-commands-and-settings.md:50` "Custom command created in settings appears immediately in popup with correct number key."
  - `plans/261021-1640-askanywhere-windows-v1/phase-06-context-and-per-app-rules.md:18` "`pinned_commands` (shown first)"
- **Suggested fix:** Use `Alt+1..9` (or number keys only while focus is on the command list, not the input), plus type-to-filter over the command list. That removes the digit collision and scales past 9. Keep per-app pinning as visual grouping only, with stable key assignment from the global `order`. Rewrite the Phase 5 criterion as "appears immediately, reachable via filter/arrow keys".

---

## Unresolved questions

1. Is a private beta before Phase 8 intended? If yes, what is its minimum scope? This decides whether Finding 6 is a reorder or a non-issue.
2. If the gate yields "swap UI to Slint", does the user accept a re-plan of Phases 3–7, or is Slint just a theoretical escape hatch?
3. What should happen if one of the 8 target apps fails capture/Replace in the spike: drop the app, degrade to clipboard+notice, or stop the project?
4. Is the Win+V history pollution from the source app's own Ctrl+C acceptable to document rather than actively delete? Deletion is invasive and not in the spec.

Status: DONE
Summary: 10 findings (2 Critical, 4 High, 4 Medium). The worst problems are the overloaded spike gate, which has no capture-failure outcome, and a settings/schema contract that Phases 3/4 consume before Phase 5 creates it. Other findings cover the non-dyn-safe provider trait, the false 6/7 overlap claim, the missing beta cut line, and unlisted trait/schema consumers.
