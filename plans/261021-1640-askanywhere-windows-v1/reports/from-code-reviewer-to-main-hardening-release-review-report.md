# Code review: hardening + release (updater, uninstall, WER, canary, licenses, CI/release, docs)

Date: 2026-10-23. Static review only: the Bash tool fails in this subagent (profile parse error), and no
PowerShell tool is available to it, so no gates were re-run here. The caller reports all gates green.
Facts about Tauri, tray-icon and the updater plugin were checked in registry sources (tauri 2.12.4,
tray-icon 0.25.1, tauri-plugin-updater 2.14.0, tokio 1.54.1) and in Tauri's NSIS template (dev branch, via WebFetch).

## Critical
None.

## High

**H1. Installing an update pauses the hotkeys for an unbounded download, and the tray does not show it** —
`src-tauri/src/app_updater.rs:123-137`, `:43-45`
- `stop_work` pauses the hotkeys *before* `update.download()`. The updater builder sets no timeout, and
  `UpdaterBuilder.timeout` defaults to `None` (updater.rs:234, 591, 849), so reqwest has no overall deadline.
- Nothing refreshes the tray after `stop_work` pauses. The icon and the "Pause" label keep showing the active state.
- How it fails: on a captive portal or a stalled Wi-Fi link, the download hangs. The hotkey stays dead
  while the tray still looks active. `installing` stays true, so every retry returns "busy", and
  About shows "Downloading…" until the app restarts. Even when nothing stalls, a slow download keeps
  the hotkeys off for its whole length.
- Fix: download (and verify) first, then `stop_work`, then install. Build the updater with a
  timeout: `app.updater_builder().timeout(Duration::from_secs(60)).build()` for `check()`, and a longer one for
  `download()`. Call `tray_menu::refresh` after pausing. The same missing timeout can wedge the
  background check thread forever (see M4).

**H2. Removing and re-creating the tray from a worker thread duplicates the menu handler and breaks a Win32 thread rule** —
`app_updater.rs:139-142`, `tray_menu.rs:62-91, 120-123`
- `TrayIconBuilder::on_menu_event` pushes onto the app-global `menu.global_event_listeners`
  (tauri tray/mod.rs:427-435). `remove_tray_by_id` → `Resource::close` only drops the icon from `tray.icons`
  (manager/tray.rs:81-91, tray/mod.rs:642-651), so the listener stays registered.
- How it fails: after one failed install (the download succeeded, then extract or `ShellExecuteW` failed,
  e.g. an antivirus quarantines the temp installer), `init` registers a second listener. Every tray click
  then runs twice:
  - Pause toggles twice, which is a no-op, so Pause is broken.
  - Settings and History open twice, and two quit threads start.
  - Each further failure adds another listener.
- The worker thread also drops the last `tray_icon::TrayIcon` (Rc-based, tray-icon lib.rs:394).
  Tauri's `unsafe impl Send` assumes main-thread use. `DestroyWindow` from a foreign thread fails, so
  the hidden tray window stays alive. Its `TaskbarCreated` handler (windows/mod.rs:371) re-adds a dead
  icon whenever Explorer restarts.
- Fix: don't remove or re-init. Hide the icon with `tray.set_visible(false)` before `install`, and on
  failure call `set_visible(true)` plus `refresh`. Both run on the main thread through `run_item_main_thread!`.

**H3. The updater private key is in the environment for the whole compile** — `.github/workflows/release.yml:103-124`
- `TAURI_SIGNING_PRIVATE_KEY` and its password are set for `pnpm tauri build`. That command runs
  `beforeBuildCommand` (Vite and every plugin in node_modules), every dependency's `build.rs`, and every proc-macro.
- Any compromised crate or npm package can read the key and sign malicious updates for every
  installed copy. Rotating it needs a bridge release, and there is no revocation.
- This departs from the plan's split, where job A builds without secrets and job B only signs.
  `--ignore-scripts` covers install-time scripts only, not build-time code.
- Fix: in `publish`, build first with no secrets in env (`pnpm tauri build --no-bundle -- --locked`).
  Then, in a step that has the secrets, run only the bundler and signing (`pnpm tauri bundle --config …`).
  Alternatively, write the updater `.sig` in a separate step with `pnpm tauri signer sign`, so only
  the signer sees the key. Check that the pinned CLI has `tauri bundle`.

## Medium

**M1. API keys are deleted even when the uninstall is cancelled** — `src-tauri/windows/nsis-hooks.nsh:15-23`
- In Tauri's template, `NSIS_HOOK_PREUNINSTALL` runs before `CheckIfAppIsRunning`.
- How it fails: AskAnywhere is running, the user ticks "delete app data", then cancels at the "app is running" prompt.
  The uninstall aborts, but every `AskAnywhere/api-key/*` credential is already gone. The still-installed
  app now fails with "no key".
- Fix: call `!insertmacro CheckIfAppIsRunning "$INSTDIR\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"` inside
  the hook before `nsExec`, or run the cleanup from `NSIS_HOOK_POSTUNINSTALL` using a copy of the exe placed in `$PLUGINSDIR`.

**M2. The release can ship with the staging key, or with a key that doesn't match the app** —
`release.yml:126-150`, `tauri.conf.json:74`
- Nothing checks that `plugins.updater.pubkey` is not the staging key, or that the `.sig` verifies against the
  embedded pubkey. If the secret holds the production key while the config still has the staging pubkey,
  every installed copy rejects all later updates and users must reinstall by hand.
- `gh release create` publishes at once (not as a draft). `releases/latest` makes it live to every
  updater before the Defender submission described in the plan.
- Fix:
  - Add a step that fails while the pubkey equals the staging value.
  - Verify the `.sig` with the configured pubkey.
  - Publish with `--draft` and promote by hand after the Defender check.

**M3. The WebView2 part of crash privacy is missing, and the privacy docs say more than the code does** —
`docs/system-architecture.md:90-94`, `docs/privacy-statement.md:3,15,33-36`, `README.md:5`
- Crash-privacy plan: "WebView2 crash reporter disabled through browser arguments". It is not implemented:
  there are no `additional_browser_args` anywhere.
- The architecture doc says "Tauri exposes no supported switch". Tauri does expose one
  (`WebviewWindowBuilder::additional_browser_args`, webview_window.rs:1080). What is unverified is
  whether WebView2 honours the flag.
- The privacy statement says "Nothing else leaves the PC", and the README says "no telemetry". But the
  WebView2 runtime's Crashpad and diagnostics follow Windows' diagnostic-data setting and can upload renderer dumps.
- Fix: either implement the browser argument (same args in every window, Tauri's defaults kept) after a
  spike, or change the docs to say WebView2 runtime diagnostics follow Windows settings. Also correct the "no supported switch" sentence.

**M4. A hung update check stops all later checks, and a failed check waits a whole day** — `app_updater.rs:61-77`
- `block_on(check)` with no timeout can block the only `update-check` thread forever (same cause as H1).
- `last` is set even when the check fails. A PC that is offline 30 s after boot doesn't retry for 24 h.
- Fix: the H1 timeout, plus retry at the next hourly tick after a failure.

## Low
- **L1** `app_updater.rs:106-111`, `tray_menu.rs:192-195`: there is no drop guard. If `install_update` panics, `installing`
  stays true (every later call returns "busy"), and in the tray path the hotkeys stay paused. Use a guard that clears the flag in `Drop`.
- **L2** `ipc_acl_tests.rs:258`: the Rust-only plugin check lists `dialog:`/`autostart:`/`fs:` but not `updater:`.
  Add it so a future `updater:default` grant fails the test.
- **L3** `lib.rs:286`: debug and dev builds also check the production endpoint and can offer to install a
  release over a dev build. Consider `if cfg!(debug_assertions) { return; }` in `start`.
- **L4** Canary:
  - The plan also listed a corrupt-settings `.bak` case. The test never opens a corrupt file
    (log_privacy_canary_test.rs:161-168).
  - `privacy-canary-scan.ps1:49` uses `-ErrorAction SilentlyContinue`, so folders it cannot read (ProgramData WER)
    are skipped without a warning and the script can still print PASS. Count the skips and fail or warn.
  - The script does not check base64, unlike the test.
- **L5** `credential_store.rs:95-113`:
  - `CredEnumerateW` returns the secret blobs too. They are freed without zeroing, unlike `load()`, so the
    comment "never the secrets" holds only for our copy.
  - `delete(name)?` stops at the first error and leaves the remaining keys. Better to keep going and report a failure at the end.
- **L6** The "busy" code also covers "install already running". The en/vi text "reading or pasting right now" is misleading for that case.
- **L7** The privacy statement table has no row saying that installing an update downloads the installer from GitHub.
  The docs also say the startup entry is removed only with "delete app data", but Tauri's template always removes the Run value.
- **L8** The OS-build check runs inside `Section Install` (after the user has gone through the pages). This works but is poor UX; `.onInit` would be better.
- **L9** `deepseek_info` (untracked, not in `.gitignore`) sits at the repo root. Confirm it holds no API key, and ignore it so a `git add -A` cannot commit it.
- **L10** The release `verify` and `publish` jobs install with `--ignore-scripts`, but CI does not. That path is
  untested until the first tag. Run CI with `--ignore-scripts` too, or accept the risk.

## Checked: no issues found
- Every `block_on` runs on a std thread (`update-check`, the tray `update` thread) or a `spawn_blocking` thread.
  Neither is a runtime-entered thread (tokio `enter_runtime` panics only when a runtime is already entered).
- No lock is held across `refresh`.
- ACL: only `settings.json` grants `app_info`/`update_check`/`update_install`; tests cover popup, history, onboarding and other.
  In the mock app (no plugin), the ACL tests reach `noUpdate`/`updateUnavailable`, so there is no network or install.
- Settings: `update_check` defaults to true (struct-level `serde(default)`) and is not merged on import (tested).
  `SettingChange::UpdateCheck` matches the UI's `{kind:"updateCheck"}`.
- `AppInfo` (camelCase `version`/`updateCheck`/`updateVersion`) matches `settings-client.ts`. Every error code has an en/vi key.
- Quit: `quit_when_idle` = `stop_work` + `exit(0)`, the same semantics. The previous version was not diffed (no git access).
- `main.rs`: the cleanup flag is handled after DLL hardening and before single-instance and logging. Hook condition: `$DeleteAppDataCheckboxState = 1` and `$UpdateMode <> 1`.
  In updater-driven updates the old uninstaller is not run at all.
- WER: per-user, by exe name, idempotent; the exclusion is removed on cleanup.
- Signing gate fails closed: every call exits 1, and the post-build `Get-AuthenticodeSignature` check requires Valid plus a timestamp.
  `%1` is passed as a separate argument, so there is no injection. The workflow `run:` blocks use no `${{ }}`; GitHub context reaches them only through env.
  Each secret is scoped to the step that uses it.
- Size gate fails closed: when no file matches, `stat` errors under `bash -e`.
- The canary test has a positive control, uses a synchronous log writer (the file is complete when read), and checks UTF-8, UTF-16 and three base64 alignments.
- No secrets are in the repo: only the public staging key, and no `*.key` files. No plan or phase IDs appear in code.

## Unresolved questions
1. Does WebView2 honour `--disable-crash-reporter` (or a similar flag)? This decides M3.
2. Does the pinned `@tauri-apps/cli` have `tauri bundle` (H3 fix), and does `--no-bundle` leave signing to the bundle step?
3. Is a non-draft release intended to go live to auto-updaters straight away (M2)?
4. What is in `deepseek_info` (L9)?

## Disposition (main, 2026-10-23)

Gates re-run after fixes: fmt, clippy -D warnings, cargo test (core 122 + canary 1, shell 59,
platform 15), ignored credential tests 2, cargo deny, clean `pnpm install --ignore-scripts` +
svelte-check 0/0 + vitest 32 + vite build, `tauri build --no-bundle` + `tauri bundle --bundles nsis`
(4.11 MiB; hook with `CheckIfAppIsRunning` compiles).

| # | Action |
|---|---|
| H1 | Fixed: download + signature check first (app keeps working), then `stop_work`, tray refreshed; updater built with a 120 s timeout (manifest and download) |
| H2 | Fixed: tray hidden/shown with `set_visible` (no remove/re-init, no second listener) |
| H3 | Fixed: `tauri build --no-bundle` without secrets, then `tauri bundle` with them (CLI 2.12.3 has `bundle -b -c`) |
| M1 | Fixed: hook runs `CheckIfAppIsRunning` before the key cleanup |
| M2 | Fixed: `write-latest-json.mjs` refuses a `.sig` key id ≠ embedded pubkey key id, and the staging key without `--allow-staging` (tested with a staging-signed file); release created as **draft**, published by the owner after the Defender submission |
| M3 | Docs corrected (architecture, privacy statement, README "no telemetry of its own"); no browser argument set: WebView2 documents none that disables dumps, and a mismatched argument set across windows breaks webview creation. User (2026-10-23): limitation accepted, not a release blocker; keep cleanup + disclosure, no undocumented flags |
| M4 | Fixed: timeout; failed checks retry at the next hourly tick |
| L1 | Fixed: drop guards clear `installing` and give back hotkeys + tray on error or panic |
| L2 | Fixed: `updater:` in the Rust-only plugin test |
| L3 | Fixed: debug builds never check on their own (About → Check now still works) |
| L4 | Fixed: damaged settings file in the canary test; scan script reports unreadable app files as INCOMPLETE (exit 2), system WER folders best effort, base64 added |
| L5 | Fixed: enumerated blobs wiped before `CredFree`; one failed delete no longer stops the rest |
| L6 | Fixed: `updateRunning` code + text |
| L7 | Fixed: installer download row; startup entry removed by any uninstall |
| L8 | Accepted: Tauri's template has no `.onInit` hook; documented |
| L9 | Not touched: `deepseek_info` is the user's file, never staged; kept out of every commit |
| L10 | Fixed: CI installs with `--ignore-scripts` too (clean install verified locally) |

Questions: 1 no documented flag → user accepted the limitation; 2 yes; 3 no (draft now); 4 user's file.
