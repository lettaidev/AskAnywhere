# Code review: core + shell (screen hotkey Ctrl+Alt+S, popup capture IPC, saved popup model)

Date 2026-10-26. Reviewed the uncommitted diff (14 files, +213/-26) against `plan.md` and `phase-01-core-and-shell.md`.
Excluded: `plans/261021-1640-.../plan.md`, `.claude/.env.example`, `context.html`.
Gate: re-ran `cargo test --workspace` via cargo-vc.cmd and it is green. I did not re-run fmt or clippy; your green run is taken as given.

## Verdict
No critical or high findings. Ship-ready for phase 1 once the low items below are decided. There is one
contract question for you to judge: the casing of `popup_model` in settings.json (M1).

## (a) Phase-1 acceptance / steps

| Item | Status | Evidence |
|---|---|---|
| `screen_hotkey()` = Ctrl+Alt+S, doc explains AltGr trade-off | met | hotkey_manager.rs:39-44 |
| Settings shows Ctrl+Alt+S as default | met (backend) | settings_commands.rs:131 formats `screen_hotkey()`; hotkey_text.rs:100-101 test |
| `screen_hotkey: None` → new default; saved custom kept | met | lib.rs:276-285 only overrides when saved |
| Precedence main > command > screen unchanged | met | hotkey_registration.rs:28-36, 67-86 untouched; on_shortcut order unchanged |
| `ModelPick: Serialize` camelCase | met | provider_config.rs:60 |
| `popup_model`, `saved_pick()`, drop in upsert/remove | met | settings_schema.rs:37, 234-260, 282, 294 |
| Only upsert/remove mutate providers (so drop is complete) | verified | grep: no other `providers.push/remove/retain` outside legacy migration |
| `merge` untouched (current kept), not imported | met (code), test gap | import_export.rs merge never touches field; see L4 |
| `ProviderStatus.saved_pick` | met | provider_setup.rs:29-30, 66 |
| `model_pick_save`: resolves, store, no `settings:changed`, no content logged | met | session_commands.rs:186-205 (no success log, plan said log id+model; omission is fine) |
| `capture_screen_area`: current id, clone target, close via table, `on_press` → start | met | screen_capture_flow.rs:84-97 |
| Not gated by pause | met | `on_press` ignores `paused` |
| `Trigger::Popup(target)`: no foreground read, rule re-checked, settle for Tray+Popup | met | screen_capture_flow.rs:115-135, 175-177 |
| ACL: build.rs, popup.json, ACL test lists | met | build.rs:23-24, popup.json:22-23, ipc_acl_tests.rs:20-21; no other capability grants them |
| Tests: format(screen)=="Ctrl+Alt+S"; old file → None; roundtrip; stale pick | met | hotkey_text.rs:100-101; settings_schema.rs tests |
| Test: `merge` keeps current `popup_model` | **missing** | L4 |
| cargo deny | not re-run (no new deps in diff) | — |

## (b) Regression walk

**close_session callers**: all 8 call sites compile against the new `bool` return. Only `start_from_popup` reads the bool.
- hotkey_manager.rs:364-366, lib.rs:150-152, lib.rs:156-157 (Blur), session_commands.rs:149 / 163-165, app_quit.rs:47, screen_capture_flow.rs:164, 229. The return value is ignored and behaviour is unchanged.

**Trigger / start callers**: hotkey (`Trigger::Hotkey`), tray (`Trigger::Tray` ×2) and popup. The `Copy` derive was dropped and the only by-value use is the `match trigger` move after `settle` is computed. OK.

**on_press after close_session**: `close_session` → `hide_with` → `HotkeyManager::end_session()` (popup_window.rs:192), so `popup_open=false`:
- If not busy → `Open(token)`.
- If the run has been busy for more than 10 s → busy is cleared → `Open`.
- If busy for less than 10 s → `Ignore`. This is L1: the popup is already gone and nothing starts.
- `Close`/`ForceClose` cannot happen. All of this runs on the main thread (sync command), so there is no interleaving with a hotkey press.

**Work token**: the work token is claimed by `on_press` and released on every path: `!ui_ready`, failed `reserve`, refusal (`show_refusal` → finish), spawn fail, the worker after the grab, and the worker's final `end_work`. Same as tray.

**Pause / Quit race**: `stop_work` closes the session on the main thread. If it runs before the click, the click sees a stale id and is refused. If it runs after, `Selecting` + Close → `cancel_request` → `RegionRequest.cancel()`, so the overlay ends and the token is released. OK.

**State table on `capture_screen_area`**:
| State | Result |
|---|---|
| Capturing | `capture=None` → locked → `Err("sessionLocked")`, popup stays |
| Selecting | `capture=None` → locked → `Err("sessionLocked")` (popup not visible anyway) |
| Ready / Done / Failed / Stopped | Close → hide → overlay |
| Streaming | Close → request cancelled → overlay (backend allows; UI disables per phase 2, consistent with ×) |
| Applying | Close ignored → `Err("busy")`, popup stays (prepare runs while visible) |
| Blocked / PasswordField capture | locked → `Err("sessionLocked")` |
| Stale id (double click) | `Err("sessionLocked")`, no second overlay (L2: wrong code) |

**Late Blur**: when `Focused(false)` arrives after the hide, `current_id` is already the new `Selecting` session, and the table ignores Blur there. OK.

**Focus**:
- `hide_with(restore_focus=true)` restores `previous_foreground` (= old target hwnd from `show_inactive(previous=target.hwnd)`) before SW_HIDE.
- `reserve(previous=target.hwnd)` then re-arms it for the new show, so Esc in the overlay → `finish(Cancelled)` → `close_session(Close)` → focus goes back to the target. Insert later → paste_flow hides with the restore.
- A tray-opened popup has `target=None`, so there is no restore (same as the tray path) and the result is Copy-only (`paste_allowed` needs a target).

**Settle**: `foreground_window::hide` is a synchronous `ShowWindow(SW_HIDE)`. The 250 ms sleep runs in the worker before `wait_closed` + grab, so the hidden popup and the refocused target have time to repaint. Same constant as tray. Still needs the manual check the plan lists (DWM fade with `shadow: true`).

**Rule re-check**: the rule is recomputed from the current settings, so a newly blocked app gets the refusal popup. `is_terminal` is kept from the original session; `password_edit` too (L6).

## (c) Public contracts
- **Old settings load**: `Settings` is `#[serde(default)]` with no `deny_unknown_fields`, so `popup_model` is optional, and the old-file test (settings_schema.rs:326-327) proves it. Older builds ignore the field (and drop it when they save).
- **Export round trip**: `export_round_trips` now carries `popup_model`.
- **Import**: does not take it (merge never assigns it; test asserts None).
- **ProviderStatus.savedPick**: additive, camelCase, and only set while still resolvable.
- **Two new IPC commands**: popup-only, ACL tested.
- **settings.json casing**: see M1.

## Findings

### Medium

**M1. `popup_model` is written camelCase inside an otherwise snake_case file.** crates/askanywhere-core/src/settings/provider_config.rs:59-64, settings_schema.rs:38
The same file stores the sibling shape `command_models.*.provider_id` (`CommandModelRef`, snake_case), while `popup_model` stores `providerId`. That mixed casing would be frozen into a persisted and exported format. Anyone editing the file by hand or importing it from another build has to know two conventions for the same concept. Changing it after release needs a serde alias forever; now it is free.
Functionally it works, so this is a call for you to make. Options:
1. **Accept**: keep the single type. This is what the plan says ("camelCase, same shape as IPC").
2. **Fix now (small)**: add a file-only type and keep `ModelPick` as the IPC type.
   ```rust
   /// The popup's saved pick as stored in settings.json.
   #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
   pub struct SavedModelPick { pub provider_id: String, pub model: String }
   ```
   Add `From` conversions both ways, and make `saved_pick()` return an owned `ModelPick`. That costs about 15 lines.
3. Reuse `CommandModelRef` (`model: Option<String>`). Not recommended: `None` means "provider default" there, which is a different meaning.

I lean to option 2 for format hygiene, but option 1 is defensible.

### Low

**L1. If the popup is closed and `on_press` does not return `Open`, the click is silently lost.** screen_capture_flow.rs:89-96
The order is: close first, then `on_press()`. If a capture or paste token is still held (less than 10 s), `on_press` returns `Ignore`. The popup has already been hidden (its answer is gone), nothing starts, and the IPC returns `Ok(())`.

Window of exposure: a popup is visible and unlocked while a token is still held. Known cases are tiny gaps:
- `paste_retry::show_again` is posted before the paste worker's `end_work`.
- `refused()` runs before `end_work`.

So this is rare, but the user loses the answer with no feedback.

Fix: refuse before closing, the same way `paste_flow::apply` checks `begin_work`.
```rust
if app.state::<HotkeyManager>().is_busy() {
    return Err("busy");
}
```
Put this before `close_session`. The remaining `other =>` branch then becomes practically unreachable; keep the log.

**L2. A stale session id is reported as `"sessionLocked"`.** screen_capture_flow.rs:85-88, session_store.rs:212-215
`unlocked_target` returns `None` both for "not the open session" and for "locked". The existing code for a stale id is `"sessionClosed"` (session_store/apply.rs:76, runs.rs:42, and it has an i18n string). Phase 2 only logs errors, so the impact is limited to logs and debugging.
Fix: return `Result<Option<TargetWindow>, &'static str>`, with `"sessionClosed"` for a stale id and `"sessionLocked"` for a locked session.

**L3. Pick resolution is written out three times.** settings_schema.rs:223-226, 235-238, 243-246
`provider(id).filter/is_some_and(has_model)` is repeated in `resolve_with_pick`, `saved_pick` and `set_popup_model`. If the "resolves" rule ever changes (for example, it starts requiring the model to be in `models`), the copies will drift.
Fix: add a private `fn resolves(&self, pick: &ModelPick) -> bool` and use it in all three.
Related: `model_pick_save` (session_commands.rs:196-204) re-implements the `TryUpdateError` mapping of `settings_admin::change` (settings_admin.rs:33-39), but without `applied()`. Consider a `settings_admin::change_quietly` (save without notify) so the error mapping and log line live in one place.

**L4. The import test proves "not imported" but not "current kept", and its comment is inaccurate.** settings_import_export.rs:246-247
- `current.popup_model` is `None` before the merge, so the plan test "merge keeps current popup_model" is missing. Nothing would catch a future `current.popup_model = None` added to merge.
- The comment "names a provider id that was just replaced" is wrong. The local `shared-id` provider is untouched; the file's provider was added under a new id, so the file's pick would point at the *local* provider (another server), which is exactly why it must not be taken.

Fix:
- Set `current.set_popup_model(Some(pick("shared-id","m")))` before the merge and assert it is still there after.
- Reword the comment along the lines of "the file's pick names its own provider id, which here is a different local provider: not taken".

**L5. Stale and awkward doc comments.**
- screen_capture_flow.rs:99: "A screen-area hotkey or tray press opened a session" now also covers the popup button.
- screen_capture_flow.rs:3-5: the module doc reflow leaves a line ending mid-sentence ("own target app),"). Reflow it.

**L6. `password_edit` is a snapshot from when the original popup opened.** screen_capture_flow.rs:124-125, session_store.rs:124
For a popup-started area, Insert is allowed unless the *old* snapshot said password field. Scenario: the popup is open on Notepad; the user clicks into a password box elsewhere in the same top-level window, comes back, clicks Capture, and Inserts. The paste could go into a password field. The hotkey path has a smaller version of the same gap (between the hotkey and Insert), and this needs focus to move inside the same hwnd. Accept, or re-read the focus with `target_window_info` for `Trigger::Popup` if cheap.

**L7. `unlocked_target` has no unit test.** session_store.rs:212
Cheap test to add in session_store_tests.rs:
- Capturing → `None`
- Ready with target → `Some(Some(_))`
- NoTarget → `Some(None)`
- Blocked → `None`
- stale id → `None`

### Informational (no change required)
- **Trust boundary.** The popup (which renders AI output) now gets one settings write. It is bounded: only configured provider/model pairs are accepted and the strings are not stored unvalidated. The worst case from a compromised popup is that it changes the saved model. Acceptable.
- **Read-only settings.** `model_pick_save` returns `"notSaved"` and logs a warning on every pick. Phase 2 should skip the call when `providerStatus.readOnly` to avoid log noise. The behaviour itself is right (the pick works for this popup, not saved, no crash).
- **Users who reset the old default are migrated too.** `set_hotkey` stores `None` when the hotkey equals the default (settings_admin.rs:143), so anyone who explicitly chose Ctrl+Alt+Shift+Space moves to Ctrl+Alt+S as well. This is inherent to "None = default".
- **Ctrl+Alt+S is now reserved even when the screen hotkey is not working.** Setting a main or command hotkey to Ctrl+Alt+S now returns `hotkeyTaken` even while the screen hotkey is inactive, for example when another app owns it (existing semantics).
- **Ctrl+Alt+S conflicts with other apps.** Besides AltGr+S, it is the JetBrains IDE "Settings" shortcut and will be stolen globally while the app runs. Worth a line in the phase-3 docs.
- **Docs are stale until phase 3.** README.md:29/60, docs/system-architecture.md:212/301 and docs/development-roadmap.md:37 still say Ctrl+Alt+Shift+Space.
- **Patterns followed.** Error codes are `&'static str`, no user content is logged (`model_pick_save` logs only the error), the main thread is used for window work, and comment density matches the surroundings.

## Recommended actions (priority)
1. Decide M1 (accept, or a file-only struct now).
2. L1: an `is_busy()` guard before `close_session` (two lines).
3. L4: add a test that merge keeps a valid current pick; fix the comment.
4. L2, L3, L5, L7: small cleanups.
5. Phase 2: skip `modelPickSave` when read-only; phase 3: docs plus the JetBrains note.

## Unresolved questions
1. M1: keep camelCase `providerId` in settings.json (as the plan says), or switch to snake_case before the first release?
2. L6: is a popup-started area allowed to rely on the original popup's password-field snapshot, or should `Trigger::Popup` re-read focus?
3. Should the backend also refuse `capture_screen_area` while Streaming (defence in depth), or is the UI-only disable enough (consistent with ×)?
