# System Architecture

Status: hotkey → capture → popup → AI answer (any number of providers in OpenAI- or
Anthropic-compatible format, set up in the settings window) → Replace / Insert below / Copy
works end to end, plus screen-area capture (drag an area; needs a vision model), with per-app
rules, command hotkeys, privacy settings, a tray menu (pause, Quit), a first-run guide, an opt-in encrypted history, signed auto-update and an installer
with full uninstall cleanup. Sections marked _(planned)_
describe the target design from the v1
plan and are not implemented yet.

## Process & crates

One process (`askanywhere.exe`) hosting Tauri 2 + WebView2.

```
src-tauri (app shell) ──► askanywhere-platform ──► askanywhere-core
        │                       (windows crate)        (no windows/tauri)
        └──────────────► askanywhere-core
ui/ (Svelte, in WebView2) ──IPC (per-window capabilities)──► src-tauri commands
```

| Crate | Owns | Must not |
|---|---|---|
| `askanywhere-core` | redaction (`SensitiveText`, `SensitiveImage`), logging, settings store + export/import, app rules (presets + user overrides), built-in commands + user command catalog, prompt builder + image prompt builder, providers (OpenAI Chat + Anthropic Messages protocols over one stream driver, HTTP policy, SSE), session state table, Markdown → plain text and → sanitized HTML, answer history store (encryption injected) | depend on `windows` or `tauri` (CI-enforced) |
| `askanywhere-platform` | `ffi_guard!`, DLL hardening, target window identity + friendly app name, running apps, capture orchestrator (UIA worker pool, grid-cell detection, clipboard capture), screen-area grab + overlay + WIC encode, DPAPI, Windows display language, clipboard snapshot/restore + owner window (delayed rendering), paste, keyboard input + capture key guard, caret, credential store, durable file replace, foreground watch, browser launcher, WebView2 crash watch, Windows Error Reporting opt-out | contain product logic |
| `src-tauri` | windows, plugins, IPC commands + capabilities, navigation guard, hotkey manager (busy/stuck rules, hotkey change, command hotkeys, screen-area hotkey) + hotkey registration, capture/paste flows, screen-area flow, session store + answer stream, provider setup/admin, settings admin + window, popup recovery, tray menu + pause + Quit, history and first-run windows, answer history recording, updater, uninstall cleanup | contain Win32 calls |

Screen-area modules:

| File | Crate / folder | Role |
|---|---|---|
| `sensitive_image.rs` | core | `SensitiveImage`: screen picture, redacted `Debug`, zeroed on drop |
| `image_prompt_builder.rs` | core | prompt for the first screen-area request (image is data, no app name) |
| `windows/gdi_dib_canvas.rs` | platform | 32-bit DIB pixel buffer (`Canvas`) for grab and overlay; zeroed before free |
| `windows/screen_grab.rs` | platform | freeze-frame of every monitor, taken before the overlay exists |
| `windows/screen_region_geometry.rs` | platform | pure drag, minimum-size and crop maths (no Win32) |
| `windows/screen_region_overlay.rs` | platform | topmost overlay over the virtual screen; one per process |
| `windows/screen_region_overlay_paint.rs` | platform | dimmed frame, undimmed selection, accent border |
| `windows/screen_region_overlay_wndproc.rs` | platform | overlay messages and every way it ends |
| `windows/wic_image_encoder.rs` | platform | scale, PNG/JPEG encode, JPEG thumbnail (WIC internal buffers are not zeroed) |
| `screen_capture_flow.rs` | src-tauri | hotkey/tray entry, blocked-app refusal, one-shot grab worker |
| `hotkey_registration.rs` | src-tauri | registration of command and screen hotkeys, screen precedence, pause |
| `session_store/screen.rs` | src-tauri | `Selecting` session: the area (or the reason there is none) becomes the capture |

## Windows

| Label | Created | Notes |
|---|---|---|
| `popup` | at startup from `tauri.conf.json`, hidden | `visible:false`, 600×500, undecorated card (`shadow:true`, Win11 round corners, drag areas + ×), no taskbar, always-on-top, `focus:false`; pre-warmed for < 200 ms show. Layout: context line + prompt → command chips → answer → action footer |
| `settings` | on demand (tray left-click / Settings, popup setup prompt, Ctrl+,; tray About → `#about`), destroyed on close | sidebar sections General / AI / Commands / Apps / Privacy / Advanced / About (version, updates, third-party licenses); capability `settings.json` grants provider, preference, hotkey, command-list, app-rule, privacy, export/import, `app_info`, `update_check`/`update_install` and `history_clear` (removes, never shows) commands; no session or history-reading commands |
| `history` | on demand (tray → History), destroyed on close | list/search (previews), full entry, copy again, delete, delete all; capability `history.json` grants only the history commands |
| `onboarding` | at start while the guide was never finished/closed, no provider exists and settings are writable; destroyed on close (closing = done) | welcome → provider form (shared, all fields typed by hand, no presets) → hotkey → try it in Notepad (ticks on `onboarding:try-it-done`, sent after a real paste/copy, no text) → done; capability `onboarding.json` grants provider list/save/test, `settings_general`, closing itself (no `open_link`) |
| `launch` | at a manual start when the guide does not open, and on a second launch (single-instance callback) unless the guide is open (then the guide comes to the front); never on a `--autostart` start; one at a time (show + build + timer under one lock), closed after 3 s (a re-show restarts the countdown) or on a click | `launch_screen.rs`, 360×200 undecorated, always-on-top, no taskbar, never focused on show (foreground tracking unchanged). Language, theme and the main hotkey (only while registered and not paused) come in the URL fragment, so no `ui_prefs`; capability `launch.json` grants only `close_launch_screen` |

Tray (`tray_menu.rs`): Capture screen area · Settings · Pause/Resume · History · About · Quit,
left-click = Settings.
Labels come from the UI's own `en.json`/`vi.json` (`tray.*`), language = setting or Windows
display language, rebuilt by `settings_admin::applied`. Pause unregisters every hotkey
(main, screen + command) on a worker (registration needs the main thread) and greys the icon; it is
not persisted. Quit (tray, or the popup footer's Quit button via `quit_app`, granted to the
popup only) pauses, closes the popup session, waits up to 5 s while a capture or
paste (clipboard restore included) holds the work token, then exits. Without a tray icon the
app falls back to the default hotkey if the saved one cannot be registered.

## Updates and installer

- **Updater** (`app_updater.rs`, `tauri-plugin-updater`, Rust only — no window gets its JS
  commands): fetches the minisign-signed `latest.json` from the latest release of the public
  `lettaidev/AskAnywhere` repo 30 s after start and then daily while
  `settings.update_check` is on (default on, never imported); the request carries no user
  data; failed checks retry hourly; debug builds never check on their own. Manifest request and
  download each time out after 120 s. A newer version adds "Install update … and restart" to
  the tray and a button to About. Install = download + signature check (app keeps working) →
  Quit's `stop_work` (pause, close popup, wait ≤ 5 s for capture/paste) → hide tray icon →
  NSIS installer in passive mode, which ends the process and starts the new version; a drop
  guard brings back the hotkeys (unless the user had paused them) and the tray icon on any
  failure or panic. Builds embed the production updater public key (key id
  `22475E77C8103F8D`); the staging key is only for update dry runs
  (`docs/deployment-guide.md`).
- **Installer** (`tauri.conf.json` + `src-tauri/windows/nsis-hooks.nsh`): NSIS per-user, no
  admin; WebView2 embedded bootstrapper; blocks Windows builds < 17763. Every uninstall removes
  the startup entry; with "delete app data" it also removes both data folders (Tauri template)
  and, after asking to close a running app, runs `askanywhere.exe --uninstall-cleanup` (handled in `main` before Tauri starts): deletes every
  `AskAnywhere/api-key/*` credential and the WER opt-out. Updates skip all of it.
- **Release** (`.github/workflows/release.yml`): `v*` tag → `verify` (no secrets: checks +
  unsigned build) → `publish` in the `release` environment (no reviewer: runs at once):
  third-party notices and `tauri build --no-bundle` without secrets, then `tauri bundle` with
  the keys (updater signature; Authenticode via `tools/sign-windows-file.ps1` only when
  `ASKANYWHERE_SIGNING_PROVIDER` is set), size and signature checks, `latest.json` (refuses a
  signature from another key than the embedded one, and the staging key), **live** release
  marked latest on this repo (workflow `GITHUB_TOKEN`, `contents: write` in that job only). CI fails installers ≥ 15 MB.

## Security baseline

- **IPC scoping.** `src-tauri/build.rs` lists every app command in `AppManifest`. Tauri
  generates `allow-<command>` permissions and denies anything a window's capability file
  (`src-tauri/capabilities/<label>.json`) does not grant. The popup can never reach
  settings/secrets commands. Tests: `src-tauri/src/lib.rs`.
- **CSP** (`tauri.conf.json`): `default-src 'self'`, `script-src 'self'`, `style-src 'self'`,
  `connect-src ipc: http://ipc.localhost`, `img-src 'self' data:` (only for the screen-area
  thumbnail; answers never render images, the sanitizer drops `<img>`),
  `form-action/base-uri/frame-src 'none'`; `freezePrototype` on. Tauri injects the CSP only into assets it serves (release builds). On
  desktop `pnpm tauri dev` loads the Vite server directly, so `ui/vite.config.ts` sends
  `devCsp` (read from `tauri.conf.json`; adds only `style-src 'unsafe-inline'` + HMR
  websocket) as a response header. Vite never inlines assets as `data:` URIs.
- **Navigation lock.** `navigation_guard` plugin applies to every webview: only
  `http(s)://tauri.localhost` / `tauri://localhost` (plus the dev server in debug builds).
  Links in answers open only after a confirm in the popup, via `open_link` (popup capability
  only; http/https, no credentials) → system browser.
- **DLL side-loading.** `SetDefaultDllDirectories(SYSTEM32 | APPLICATION_DIR)` is the first
  call in `main` (fail closed); linker `/DEPENDENTLOADFLAG:0x800` covers loader imports.
- **App manifest** (`src-tauri/windows-app-manifest.xml`) is embedded by the linker for all
  targets so test binaries load too.
- **FFI panics.** Every `extern "system"` callback body runs in `ffi_guard!`
  (`catch_unwind` → log location → safe default); so is any plugin callback invoked from a
  Win32 window procedure (e.g. single-instance). The panic hook is installed first in `run()`
  and logs location only.
- **Crash dumps.** At every start the exe is excluded from Windows Error Reporting for the
  user (`WerAddExcludedApplication`), so no dump of process memory (user text, keys) is
  queued or uploaded. WebView2 is not covered: its crash dumps go to the app's own
  `EBWebView\Crashpad` folder (removed on uninstall) and its crash/diagnostic uploads follow
  the Windows diagnostic-data setting. WebView2 documents no browser argument that disables
  them (Tauri could pass one via `additional_browser_args`, identical for every window), so
  none is set.
- **Privacy canary.** `crates/askanywhere-core/tests/log_privacy_canary_test.rs` (CI) pushes
  canary text, answer, a screen-area image and key through the log writer, panic hook,
  provider errors, settings and export, then scans every file (UTF-8, UTF-16, base64).
  `tools/privacy-canary-scan.ps1` does the same over the real app folders and WER/CrashDumps
  after a manual run; `-Images` also flags image data URLs and PNG/JPEG base64 on disk.

## Logging

`tracing` → size-rotated file `app_log_dir()/askanywhere.log` (5 × 1 MB), level INFO,
stderr mirror in debug builds. Logging never blocks startup: if the file cannot be opened the
app runs without the file layer; if rotation fails (file held open) it keeps appending to the
current file and retries after 60 s. User text is `SensitiveText` (`Debug`/`Display` print
`<redacted len=N>`); screen pictures are `SensitiveImage` (`Debug` prints type, size and byte
count); keys are `secrecy::SecretString`. Data/log paths come only from
Tauri path APIs so the NSIS uninstaller can remove them.

## Main flow

1. **Hotkey** (default `Ctrl+Alt+Space`, changeable without restart; or a command's own
   hotkey; main thread): ignored while a capture/paste runs (released
   after 10 s as stuck; run tokens stop a late run from touching a newer one) or while the
   popup page is not loaded. Record the target (foreground hwnd + pid + start time, Store-app
   content pid, exe + friendly name from its version info, elevation, terminal, password
   edit), resolve its app rule (built-in preset by exe name, the user's changes field by
   field on top; console windows stay terminals), arm the key guard (low-level hook swallows
   typed keys until the popup has focus), show the popup without activation at the caret
   (else cursor). Blocked apps (password managers, the user's blocklist) get a notice only:
   no key is sent, nothing is read, a command hotkey does nothing.
2. **Capture** (worker): elevated / password field → unsupported. UIA on a replaceable worker
   (400 ms deadline, 60 s per-app cool-down) unless the rule says clipboard only
   (Chromium/Electron/Qt chat apps, VS Code, new Outlook); UIA also reports whether focus is
   on a grid cell that is not being edited (Excel "Ready" mode). "UI Automation only"
   (Privacy) never goes further. Otherwise the clipboard fallback runs without asking: the
   hotkey press is the user's go-ahead, and Windows clipboard history / cloud settings are
   never read or changed. Fallback: modifiers released →
   whitelisted clipboard snapshot (500 ms, hung-owner and 64 MB checks) → one `SendInput`
   Ctrl+C (Ctrl+Shift+C in terminals) → copy must come from the target → restore while the
   copy is still the target's. Text over the input limit (20 000 characters by default,
   1 000–100 000 in Advanced) is cut (popup warns).
3. **Ready** (main thread): store the result in the session, activate the popup (verified),
   disarm the key guard. Empty selection → "ask anything" (commands off). The app's pinned
   commands are listed first, keeping their global Alt+N numbers. A command hotkey starts its
   command now (Enter still applies).
4. **Request** (async task): command (Alt+1..9 = first nine commands that are on, in the
   user's order; the chips stay for the whole popup session, off while an answer streams or
   pastes, and a command after an answer starts a new one on the same selection) or
   prompt → `prompt_builder` (user-editable rules + the fixed "text is data"
   rule + command instruction + optional answer language + the app's friendly name, never a
   window title or URL, unless turned off in Privacy; user text inside
   `<text-{nonce}>` markers) →
   provider and model (`Settings::resolve_with_pick`): the model picked in the popup header
   (sent with every run of that popup, a command hotkey's auto-run included; it is saved as
   `popup_model` and every new popup starts on it, also after a restart, until Auto is picked),
   else the command's own
   choice, else the default provider's default model; regenerate and follow-ups keep the
   command; a pick whose model was removed meanwhile fails as `modelUnavailable`. The model
   name (never user text) is logged with "request started" → `Provider::stream` in its API
   format: OpenAI Chat
   (Bearer) or Anthropic Messages (`x-api-key`, `anthropic-version`, `max_tokens`). The request
   goes to the saved endpoint URL exactly as typed (query string kept); the format decides body,
   headers, stream and error parsing, never the URL. Streaming SSE or one non-streamed reply. Pieces go to the
   session and to the popup as `session:chunk` events (session id + run); reasoning before
   the first text sends one `session:thinking` ("Thinking…"), reasoning text is never shown.
   The popup renders sanitized Markdown at most every 60 ms. An answer stopped by the output
   limit ends as `cutOff` (part kept), a refused one as `contentBlocked`; HTTP errors are
   classed from status + body (`invalidKey`, `quota`, `modelNotFound`, `contextTooLong`,
   `endpointNotFound`, `imageNotSupported`, `server`, …) and Retry re-runs the request. Stop / close / a newer run aborts the task, which drops the HTTP request.
   Follow-up appends the answer and the question to the conversation; Regenerate re-runs it.
5. **Replace / Insert below** (worker): answer → paste text (rewrite commands such as fix,
   shorter, translate: as written, so the user's own Markdown/markup survives; generated
   answers: Markdown markers stripped, HTML-looking text kept) → identity + snapshot while
   the popup is up (failure → back to the result with a notice) → hide hands
   the foreground back → keys up → payload offered by our clipboard owner window with delayed
   rendering (kept out of history/cloud) → foreground + focus verified → `SendInput`: Ctrl+V
   as one batch; Insert below sends Right + the app's newline key first as its own batch,
   waits 100 ms and re-checks focus (Ctrl+V right behind Enter types a plain "v" in Windows
   11 Notepad) → restore after the target read it (+150 ms) or 3 s, only while we still own
   the clipboard. If the answer did not reach the target after all (focus moved, clipboard
   busy, only the line break went in), the popup comes back with the answer and a notice. Terminals and administrator apps are Copy-only.
   If the user went back to the app while the popup was open, Replace copies instead (the
   selection may have changed). Nothing selected → Insert below pastes at the caret.
   Apps whose rule pastes rich text (Word, Outlook) get sanitized HTML next to the plain
   text for generated answers (allowlisted tags only; typed HTML stays visible text; no
   images; a link only if its exact URL was in the user's own text). A selection holding an
   embedded object (U+FFFC) refuses Replace (Insert below / Copy still work); a selection
   ending with a paragraph mark is replaced with text ending in one (not in chat apps). In a
   grid cell that is not being edited (or in Excel when UI Automation cannot tell), a
   result with line breaks or tabs, or one that starts like a formula, is not pasted and
   Insert below is off. Built-in terminal apps stay Copy-only whatever the user's rule says.
6. **Copy**: ordinary clipboard write (no restore), popup hides.

### Screen area

Started by the screen-area hotkey (default `Ctrl+Alt+S`), the tray item "Capture screen area"
(works while hotkeys are paused; no target app, so Copy only), or the popup header's button
(`capture_screen_area(sessionId)`, popup only). The button closes the popup like its ×, refuses
while a selection is read, a paste starts or a capture runs (also when the popup is locked or
closed), then starts on the popup's own target app: Insert pastes there; a popup opened from the
tray stays Copy only. Pause turns the screen hotkey off too, not the button.

1. **Hotkey / tray / popup button** (main thread): remember the foreground app (the Insert
   target; a popup button press keeps the popup's own), refuse
   blocked apps (password managers, the user's blocklist) before any picture is taken, reserve
   the popup show and start the session in `Selecting` (popup still hidden). Hotkey priority:
   main > command hotkeys > screen; a command hotkey equal to the screen keys holds them until
   released.
2. **Grab** (one-shot worker, `screen_capture_flow.rs`): freeze-frame of every monitor (BitBlt,
   per-monitor DPI v2). The busy/work token is held only during the grab. The overlay shows the
   frame dimmed; a drag shows the area undimmed with a border.
3. **Cancel**: Esc, right-click, a drag under 8 logical px, losing the foreground (Alt+Tab,
   Win+L), the hotkey again, or 2 minutes end the overlay with no popup. Ending the session any
   other way cancels the overlay through its `RegionRequest`.
4. **Encode** (`wic_image_encoder.rs`): crop, scale to ≤ 1568 px on the long side; PNG, or JPEG
   0.85 then 0.6 when the PNG exceeds the 5 MiB base64 upload limit; plus a ≤ 480 px JPEG
   thumbnail.
5. **Ready** (main thread): store the picture in the session, show and focus the popup near
   the cursor. A grab or encode failure shows an ask-anything popup with "Couldn't capture the
   screen".
6. **Request**: the image goes only in the first user turn (OpenAI format: `image_url` data URL
   content part; Anthropic: `image` block) and is kept for Regenerate and follow-ups. No app
   name is sent. A model that cannot read images fails as `imageNotSupported`.
7. **Actions**: Replace is never offered (refused as `replaceNotForScreen`). Enter = Copy;
   Insert (Ctrl+Enter) pastes at the caret where paste is allowed (not terminals, admin apps,
   password fields or with no target; a multi-line answer is refused into a selected spreadsheet
   cell).
8. **History**: an entry carries `screen_area: true` (field omitted otherwise) with the question
   and answer. The picture is never stored.

## Session state machine

`askanywhere_core::session_state_table` is authoritative: Capturing (text) or Selecting (screen
area, overlay up) → Ready → Streaming → Done / Failed / Stopped → Applying → closed. Every IPC
call and event carries the session id
(the popup's show sequence) and stale ids or runs are dropped, in Rust and in the UI.
Capturing and Applying ignore Esc/close/hotkey; Selecting ends only on a finished region or a
close/hotkey (cancel); blur closes only Ready, and only when `close_on_blur` is on. Every hide path clears the session and cancels its request, so a warm
popup never shows previous content.

## Settings and secrets

- `app_data_dir()/settings.json` (`schema_version` 2, serde defaults for new fields), one
  writer at a time: `.tmp` (synced) → previous file copied to `.bak` → `MoveFileExW`
  write-through replace with retries. Unreadable or newer-version files are never
  overwritten: the store runs read-only until the user resets.
- Providers (`settings.providers`): id, name, API format (`openai` | `anthropic`, no default:
  the form requires a pick), endpoint URL (complete, used as typed; no credentials, `#fragment`
  or plain `http` to a non-loopback host),
  `model` (the default model; kept as its own field so older builds still read the file),
  `models` (every model, the default among them, ≤ 50, each once), streaming, first-token
  timeout, max output tokens; `default_provider`; `command_models` (command id → provider +
  optional model, which must be in that provider's `models`; removing a model from the list
  sends its commands to the provider's default). Same shape for cloud and local servers.
  On every load and import, each provider's `models` gets its default model plus every model
  a command names for it (old free-text choices; one that fails the checks falls back to the
  default).
- Schema 1 files (providers with `base_url`, or the single `provider` field of the earliest
  builds) are not migrated (`legacy_provider_drop.rs`): reading drops those providers with their
  command model choices, default and popup pick; at app start their API keys are deleted from
  Credential Manager and `settings.json` is rewritten (previous file kept as `.bak`). Read-only
  files (newer or unreadable) are untouched. The user re-enters providers by hand.
- Popup model picker: `provider_status` lists every provider's models (names only, no URL
  or key); with two or more the header badge becomes a native select (Auto + models grouped
  by provider), off while an answer streams or pastes, reloaded on `settings:changed`. A pick
  is saved 400 ms after the last one through `model_pick_save(model)` (popup only, `None` =
  Auto; no `settings:changed`; not saved when the settings file is read-only, then it lasts for
  that popup only). `ProviderStatus.savedPick` carries it, only while its provider still lists
  the model.
- API keys: Windows Credential Manager, generic credential `AskAnywhere/api-key/{provider id}/{origin}`,
  saved for this machine only (no roaming); optional (local servers). Bound to the endpoint URL's
  origin, so a changed URL never receives the old key; changing the origin or deleting the
  provider deletes the old key. Only the settings window can save or remove keys (keep /
  replace / clear); no command returns one (the window sees `hasKey`).
- Commands (`settings.commands`, `command_catalog`): the 5 built-ins (Ask, Explain,
  Summarize, Translate, Rewrite; `builtin_commands`) stored as overrides by id
  (unset field = shipped text, so later fixes arrive; off, never deleted) plus custom
  commands (`custom-<random>`); list order = Alt+N order; built-ins missing from the list are
  appended, stored ids no built-in has any more are dropped (with their edits). A built-in
  shows its Lucide icon (`icon`, drawn by `ui/src/lib/icon.svelte`) unless the user set an
  emoji; custom commands show their emoji. Fields: name, emoji, instruction, default action,
  answer language, own hotkey
  (unique, not the main one, must register), provider/model (`command_models`). Restore:
  built-ins only (custom kept) or all. Command hotkeys are registered after every settings
  change and at startup (new ones registered, dropped ones released; paused ⇒ stored only).
- App rules (`settings.app_rules`, lowercase exe → changed fields only: kind of app,
  new-line key, capture method, paste format, blocked, pinned commands); the Apps tab lists
  presets and the user's apps (running-app picker, names only). Up to 200 apps, 9 pins.
- Privacy: `share_app_name`, `capture_uia_only` (an import can turn it on, never off),
  `history_enabled` (default off; never imported).
- `popup_model` (`null` = Auto; `{provider_id, model}`, snake_case in the file, camelCase over
  IPC): the model last picked in the popup. Dropped when its provider or model is removed, not
  imported (provider ids change on import), exported with the rest.
- `onboarding_done` (never imported): the first-run guide was finished or closed.
- History (`history.jsonl` in the non-roaming local app data folder): one line per answer,
  `<random id>:<base64(DPAPI user scope + app entropy (JSON entry))>`; entry = time, friendly
  app name, command id, typed prompt/follow-up, selection, answer; a screen-area entry adds
  `screen_area: true` (omitted otherwise) and never holds a picture. Written after an answer
  finishes, only while enabled; at 1 100 lines the newest 1 000 are rewritten through a temp
  file + atomic replace; unreadable lines are skipped; Delete all removes the file; turning
  history off offers to delete it.
- Preferences: `ai_rules` (`None` = shipped), `hotkey` (`None` = default; Ctrl or Alt
  required), `screen_hotkey` (`None` = `Ctrl+Alt+S`; Settings → General "Screen area
  hotkey"; the old default `Ctrl+Alt+Shift+Space` was stored as `None`, so those users move to
  the new one, a custom saved value stays), `language` (system/vi/en), `theme`
  (system/light/dark, `data-theme` on both windows), `max_input_chars`, `close_on_blur`. Every settings-window change emits
  `settings:changed` to the warm popup, which reloads commands and preferences.
- Hotkey change: the new hotkey is registered before the old one is released (taken by
  another app → old one stays, "already used"); while paused it is only stored. The screen-area
  hotkey follows the same rules.
- Export/import (Advanced; Rust file dialogs via `tauri-plugin-dialog`, no JS permissions):
  export = settings JSON (keys never in it). Import (≤ 1 MB, newer schema refused) merges:
  providers get new ids and no key (a file can never route a saved key elsewhere); providers
  of an old (schema 1, `base_url`) export are skipped and counted, current keys untouched; built-ins
  merge by id, custom commands are added under new ids (command hotkeys checked like an
  edit; one already in use is dropped), app rules replace those of the same app (but never
  unblock a password manager or un-terminal a terminal), "UI Automation only" can only be
  turned on, preferences are taken (not `popup_model`); the file's
  hotkey applies only if it registers. Every entry is checked like an edit.
- Launch at startup: `tauri-plugin-autostart` (HKCU Run entry is the source of truth, Rust
  only). The entry runs the exe with `--autostart` (no launch screen). Entries made before
  the flag existed (dev builds only) get it when the setting is turned off and on.
- Settings window (`settings` label, own capability): created on open (popup setup prompt,
  Settings link, Ctrl+,; built off the main thread, which would deadlock on Windows),
  destroyed on close; opens on the AI tab while no provider exists. AI tab: providers list,
  shared provider form, typed by hand (name, API format, endpoint URL, optional key, model
  list with one default, advanced: streaming, first-token timeout, max output tokens for
  Anthropic); no presets, no suggestions. Test connection sends one small non-streamed chat
  request (`max_tokens` 16 in Anthropic format) to the endpoint with the default model; no
  `/models` listing. Global rules. The command editor picks a model from the chosen
  provider's list.
- HTTP: reqwest with OS TLS (schannel: Windows certificate store), system proxy, no
  redirects, `http://` only to loopback (never through a proxy), no `user:pass@` URLs,
  connect 10 s, first stream event 30 s (per provider), idle 60 s; keep-alive pings never
  extend the first-token wait; an answer whose stream ends without an end marker or finish
  reason is an error. The popup's WebView2 browser shortcuts (reload, print, find,
  zoom) are off.

## Popup recovery

A WebView2 render process that exits or hangs → page reload; a lost browser process → the
popup window is destroyed and rebuilt from `tauri.conf.json`. Captures are refused until the
page reports it has loaded.

Per-app results: `docs/app-compatibility-matrix.md`.
