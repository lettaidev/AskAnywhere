# Phase 3 — Shell: hotkey slot, tray, capture flow, session, apply, history

Crate: `src-tauri` (+ `crates/askanywhere-platform/src/capture.rs`, the platform↔shell
contract, changed here so every exhaustive match changes in the same commit). No Win32 calls
in src-tauri: only platform functions. Context: phase 1/2 contracts, `docs/system-architecture.md`
"Main flow" + "Session state machine", `docs/code-standards.md` (popup window, IPC).

## Requirements
- Ctrl+Alt+Shift+Space default; same rules as the main hotkey: Pressed-only, busy/stuck/work token,
  popup open ⇒ press closes it, Pause unregisters it, change = register new before releasing
  old, paused ⇒ stored only. Unique vs main and command hotkeys, both directions.
- Precedence when a stored/default value collides (upgrade case: user already has Ctrl+Alt+Shift+Space
  as main or command hotkey): main > command hotkeys > screen. The screen hotkey then stays
  unregistered and Settings shows it inactive; nothing the user set before stops working.
- Token held only for the grab; session state `Selecting` while the overlay is up; popup
  hidden until a region is chosen; cancel ⇒ no popup, session ended, focus back.
- Blocked foreground app ⇒ no grab, no overlay: popup with the existing blocked notice.
- No Replace; Insert pastes at the caret; Copy-only for terminal / elevated / password-field
  focus / no target / tray trigger.

## Files
| Action | File | What |
|---|---|---|
| modify | `crates/askanywhere-platform/src/capture.rs:12-36` | `pub struct ScreenImage { upload: Arc<SensitiveImage>, thumbnail: Arc<SensitiveImage> }` (Debug redacted via `SensitiveImage`); `CaptureResult::ScreenArea(ScreenImage)`; `UnsupportedReason::ScreenUnavailable` |
| create | `src-tauri/src/screen_capture_flow.rs` (~190) | trigger → grab → overlay → encode → popup |
| modify | `src-tauri/src/capture_flow.rs:28-117` | extract `pub(crate) fn show_refusal(app, token, hotkey_at, target, rule, reason)` from the blocked/no-target branches (`:69-80`), reused by the screen flow |
| modify | `src-tauri/src/hotkey_manager.rs` | screen slot, dispatch, registration precedence |
| create | `src-tauri/src/hotkey_manager_tests.rs` | move tests `:400-566` out (file size), add new ones |
| modify | `src-tauri/src/popup_window.rs:52-84,125-155` | split `show_inactive` → `reserve` + `show_reserved`; `hide_with` cancels the overlay |
| modify | `src-tauri/src/session_store.rs:102-118,140-167` | `paste_allowed` / `is_screen()`; `mod screen;` |
| create | `src-tauri/src/session_store/screen.rs` (~90) | `begin_selecting`, `store_screen_capture`, `screen_image()` |
| modify | `src-tauri/src/session_store/runs.rs:62-96,117-132` | image builder for Command/Prompt; `screen_area` history flag |
| modify | `src-tauri/src/session_store/apply.rs:71-100` | Replace refused; Insert = paste at caret |
| modify | `src-tauri/src/session_view.rs:120-248` | `image`, `capture:"screen"`, `selecting`, `screenUnavailable`, replace blocked |
| modify | `src-tauri/src/answer_stream.rs:40-52` | log `image = bool` on "request started" |
| modify | `src-tauri/src/tray_menu.rs:25-31,139-149,181-191` | item `capture_screen` (first), handler |
| modify | `src-tauri/src/settings_admin.rs:81-140,142-188` | slot-aware `set_hotkey`, command-hotkey conflict, import |
| modify | `src-tauri/src/ipc/settings_commands.rs:29-47,117-136,178-182` | `GeneralView` screen fields; `hotkey_set(hotkey, slot: Option<HotkeySlot>)` |
| modify | `src-tauri/src/ipc/history_commands.rs:30-60,112,135` | `screen_area` in item/entry views |
| modify | `src-tauri/src/lib.rs:41-163` | `mod screen_capture_flow;` + startup initial screen hotkey |
| modify | `src-tauri/src/session_store_tests.rs` | screen session tests |

`build.rs`, `capabilities/*.json`, `ipc_acl_tests.rs`: **unchanged** (no new command). Settings
field `screen_hotkey` + import/export merge are core (phase 1 step 9).

## Steps
1. **capture.rs contract** (above). Compile errors then list every exhaustive match to update:
   `session_view.rs:172-191` (`describe`), `session_store.rs:102-118`, `apply.rs:81` (verified by grep; `capture_flow.rs:134-137` already has `_ => 0`).
2. **HotkeyManager** — `HotkeySlot { Main, Screen }` (serde camelCase, also the IPC arg).
   - Replace `main`+`registered` with a small `Slot { shortcut: Mutex<Shortcut>, registered: AtomicBool }`
     for each of main/screen; `change_main` → `change(slot, new, register, unregister)` (same
     body as `:194-218`); keep `main()`, add `screen()`, `is_registered(slot)`, `set_initial(slot, s)`.
   - `screen_hotkey()` default `Ctrl+Alt+Shift+Space` (`Modifiers::CONTROL | ALT | SHIFT`, `Code::Space`).
   - `register_all` (`:293-323`): main, then commands, then screen only if `!= main` and not a
     command shortcut. `set_commands` (`:254-289`): never register `== main` (existing); a command hotkey
     `== screen` wins (screen released, waits); at the end retry a waiting screen slot when it
     no longer conflicts. save_command/import refuse the screen keys unless a command already
     holds them.
   - `apply_pause` (`:343-356`): also clear screen `registered`. `unregister_all` already releases it.
   - `on_shortcut` (`:369-398`): dispatch `Main | Screen | Command(id)`; `Screen` + `Open(token)`
     → `screen_capture_flow::start(app, token, Trigger::Hotkey)`; Close/ForceClose/Ignore as today.
3. **popup_window**: `reserve(app, hotkey_at, previous) -> u64` (bumps seq, stores previous;
   no show) and `show_reserved(app, seq, anchor) -> bool` (`:70-83`; false + `hide` on failure).
   `show_inactive` = `reserve` + `show_reserved` (callers `capture_flow.rs:57`, `paste_retry.rs:42`
   unchanged). `hide_with`: first call `screen_capture_flow::cancel_overlay()` (posts close; no-op
   when none) so every hide path (hotkey, Quit, recovery, ForceClose) also ends an overlay.
4. **screen_capture_flow.rs**
   - `start(app, token, trigger)` (main thread): `popup_recovery::ui_ready()` else end
     work+session (as `capture_flow.rs:30-36`). Target: `Trigger::Hotkey` →
     `foreground_target()` filtered like `capture_flow.rs:42-49`; `Trigger::Tray` → `None`.
     Rule via `capture_flow::app_rule`. Blocked → `capture_flow::show_refusal(.., Blocked)`, return.
     `seq = reserve(app, now, target.hwnd)`; `SessionStore::begin_selecting(seq, target, rule, pinned)`.
   - Worker thread `screen-capture` (spawn failure → `end_work` + `close_session(seq, Close)`):
     tray → sleep 250 ms; COM MTA scope; `grab_virtual_screen()` in `catch_unwind`;
     `end_work(token)`; grab error → main: `store_screen_failure(seq)` → show + activate (status
     `screenUnavailable`, prompt still usable like no-target).
     Fresh `Arc<RegionRequest>` per session (stored in the session; Hotkey/Close/every hide path
     calls `request.cancel()`, safe before the overlay exists). `select_region(frame, &request)`
     (takes the frame, returns the cropped area): `Ok(None)` → main: `close_session(app, seq, Close)`;
     `Err(_)` → `store_screen_failure` (`screenUnavailable`); `Ok(Some(area))` → `encode_area(&area)`
     (upload + thumbnail, one pass) → drop area → main `finish`.
     Encode error → `store_screen_failure` (log `imageTooLarge`/`encode`). Thread is one-shot per overlay.
   - `finish` (main, inside `ffi_guard!` like `capture_flow.rs:99-101`): `store_screen_capture(seq, image)`;
     false (session closed meanwhile) → drop; true → `show_reserved(seq, None)` (near cursor = end of drag) + `activate(seq)`.
     Log `seq, width, height, bytes, format, grab_ms, encode_ms` ("screen area captured") — metadata only.
   - `start_from_tray(app)`: `on_press()`; `Close` → `popup_window::hide` then `on_press()` once more;
     `Open(t)` → `start(app, t, Trigger::Tray)`; `Ignore`/`ForceClose` as the hotkey.
   - Cancel = the session's `RegionRequest::cancel()` (no global cancel: a late cancel never hits a newer overlay).
5. **Session** (`session_store/screen.rs`): `begin_selecting` = `begin` + state `Selecting`;
   `store_screen_capture(id, ScreenImage) -> bool` (sets `capture = ScreenArea`, `grid_cell` =
   spreadsheet guess as `session_store.rs:157-163`, transition `CaptureFinished`);
   `store_screen_failure(id)` (`Unsupported(ScreenUnavailable)`); `Session::screen_image()`.
   `paste_allowed`: add `ScreenArea` to the match and `!(screen && t.password_edit)`.
   `locked()` unchanged (ScreenArea is not locked).
6. **runs.rs**: in `Command`/`Prompt` arms, if `s.screen_image()` → `image_prompt_builder::build(task, &image.upload, rules)` (no app name),
   `rewrite = false`, default action = command's (Replace is blocked in view/apply); else today's
   code untouched. `history_entry`: `entry.screen_area = s.is_screen()` (input is `None`: no selection).
7. **apply.rs** (`:81-100`): `nothing_selected = Empty | ScreenArea`; new arm
   `ApplyAction::Replace if s.is_screen() => Err("replaceNotForScreen")` right after the
   `paste_allowed` arm; InsertBelow on screen falls into the existing nothing-selected arm
   (paste at caret, grid-cell checks via `replace_refusal`, which never sees `has_object` on screen).
8. **session_view.rs**: `image: Option<String>` = thumbnail `data_url()` (only when ScreenArea);
   `describe`: `ScreenArea → ("screen", None)`, `ScreenUnavailable → "screenUnavailable"`;
   `state_name(Selecting) = "selecting"`; `replace_blocked = Some("screenArea")` for screen
   sessions (so `default_action` Replace → `copy`), else `replace_refusal()`.
9. **tray_menu.rs**: `CAPTURE = "captureScreen"` item first, label `tray.captureScreen`;
   `on_menu` → `screen_capture_flow::start_from_tray(app)` (main thread already).
10. **settings_admin / settings_commands**: `set_hotkey(app, text, slot)`: refuse
    `hotkeyTaken` if equal to the other slot or any command hotkey; register via `change(slot)`;
    save `hotkey` / `screen_hotkey` (`None` when default). `save_command` (`:87-101`): also
    refuse `== screen`. `import` (`:142-188`): screen hotkey from file applied only if it
    registers and is unique, else kept (`hotkey_kept = true`); `normalize_command_hotkeys`
    filter also `!= screen`. `GeneralView` + `screen_hotkey`, `screen_hotkey_default`,
    `screen_hotkey_active`. `hotkey_set(hotkey, slot: Option<HotkeySlot>)` (missing = Main → onboarding/old UI unchanged).
11. **lib.rs startup** (`:142-163`): parse saved `screen_hotkey` → `set_initial(Screen, ..)`
    (unparsable → warn, default); `register_all` applies precedence. No tray-less fallback
    needed for screen (main hotkey is the way in).
12. **history_commands.rs**: `screen_area: bool` on list item + entry views.

## Tests (`cargo test -p askanywhere`)
- hotkey_manager_tests: screen change keeps old until new registers; paused ⇒ stored only;
  command hotkeys never take main and win over the screen hotkey; screen not registered when it
  equals main or a command hotkey, registered after that command hotkey is removed; screen
  press while popup open → `Close`; while busy → `Ignore`; existing tests moved unchanged.
- session_store_tests: `begin_selecting` + Hotkey/Close → closed, Esc-like events otherwise
  ignored; `store_screen_capture` stale id → false; view: `capture=="screen"`, `image` starts
  `data:image/jpeg;base64,`, `selection` none, `replaceBlocked=="screenArea"`, `defaultAction`
  never `replace`; Command run → `request.messages[0].image.is_some()`, no `<text-`;
  Regenerate/follow-up keep image on message 0; Replace → `replaceNotForScreen`; InsertBelow →
  `Paste(PasteMode::Replace)`; Copy ok; elevated / terminal / password_edit / no target →
  `paste_allowed == false`; Excel target → multi-line Insert refused (`multiLineInCell`);
  `history_entry.screen_area` true, `input` none; paste-retry `SessionResult` keeps the image.
- tray_menu: `tray.captureScreen` present in en and vi (`text(true, ..) != key`).
- ipc_acl_tests: unchanged and green (no new command).

## Risks / rollback
| Risk | L×I | Mitigation |
|---|---|---|
| Overlay outlives its session (hide path missed) | L×H | `hide_with` always calls `cancel_overlay`; worker result needs a live `Selecting` session |
| Default Ctrl+Alt+Shift+Space collides with an existing user hotkey on upgrade | M×M | precedence main > command > screen; Settings shows inactive; no silent loss |
| Keys typed between overlay close and popup focus reach the target | L×L | window is ~100–300 ms; overlay holds focus during the drag; accept (document) |
| Tray menu fade-out in the frame | M×L | 250 ms delay on tray trigger |
| `hotkey_manager.rs` grows past readability | M×L | tests moved out; slot struct removes duplicated main/screen code |
Rollback: revert phase commit; settings `screen_hotkey` is ignored by older builds (serde default, unknown fields allowed).
