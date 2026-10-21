---
phase: 7
title: "Product shell"
status: pending
priority: P2
effort: "5d"
dependencies: [4, 5, 6]
---

# Phase 7: Product shell

## Overview
Tray menu, pause, first-run onboarding with live try-out, opt-in encrypted local history, auto-updater, About. (i18n base already built in phase 3.)

## Requirements
- Functional:
  - Tray: Open AI · Settings · Pause/Resume · History · About · Quit. Pause → `hotkey_manager` unregisters **all** hotkeys (main + per-command); any re-register respects pause; tray icon dimmed. [RT-8]
  - Onboarding (first run): welcome → provider (shared form) + key + Test connection (model listing) → hotkey intro → try-it on sample text in our window → then "try it in Notepad" prompt → done → tray + toast. Free-tier key guidance (Gemini) for users without a key. [RT-5]
  - History (OFF by default): view, search, copy again, delete entry, clear all.
  - Updater: check at start + every 24 h (toggle); "Install & restart" from tray/notification; waits until no session is Capturing/Applying. [RT-1]
  - Quit waits for in-progress paste/restore.
- Non-functional: onboarding/history windows created on demand, destroyed on close, each with own capability; update check sends no user data.

## Architecture
- Tray via Tauri `TrayIconBuilder`; labels from i18n; rebuild on language change.
- **History** [RT-15]: `history.jsonl` in `app_local_data_dir` (non-roaming); each line DPAPI-encrypted (`CryptProtectData`, user scope); cap 1000 entries; compaction via same atomic write as settings; Clear = delete file + recreate; turning OFF offers delete. Entry `{ts, app_friendly_name, command_id, input, output}`. Session writes via hook in `session.rs` only when enabled.
- **Updater** [RT-14]: `tauri-plugin-updater`, `latest.json` + installers on the **public `askanywhere-releases` repo's** GitHub Releases (source repo stays private; endpoint `https://github.com/<owner>/askanywhere-releases/releases/latest/download/latest.json`); <!-- Updated: Validation Session 1 - proprietary + public releases repo --> production keypair generated offline, private key backed up offline (two locations) + rotation runbook in `docs/deployment-guide.md`; **separate staging keypair** for dry runs.

## Related Code Files
- Create: `src-tauri/src/{tray_menu.rs,onboarding_window.rs,history_window.rs,update_checker.rs}`, `src-tauri/capabilities/{onboarding.json,history.json}`
- Create: `src-tauri/src/ipc/{history_commands.rs,onboarding_commands.rs}`
- Modify: `src-tauri/src/{hotkey_manager.rs,app_state.rs}` (pause, quit/update idle wait), `src-tauri/build.rs`, `src-tauri/tauri.conf.json` (updater pubkey, endpoints)
- Create: `crates/askanywhere-core/src/history/{mod.rs,history_store.rs}`, `crates/askanywhere-platform/src/windows/dpapi.rs`
- Modify: `crates/askanywhere-core/src/session.rs` (history hook), `crates/askanywhere-core/src/settings/settings_schema.rs` (history/update toggles, first-run flag)
- Create: `ui/src/onboarding/{main.ts,onboarding-app.svelte,welcome-step.svelte,provider-step.svelte,hotkey-step.svelte,try-it-step.svelte}`, `ui/src/history/{main.ts,history-app.svelte,history-entry.svelte}`
- Modify: `ui/src/settings/{general-tab.svelte,privacy-tab.svelte}`, `ui/src/lib/i18n/{vi,en}.json`

## Implementation Steps
1. Tray + pause via `hotkey_manager` + tests (pause then edit hotkey → still paused).
2. History store + DPAPI + tests (append, cap/compact atomic, delete, clear removes file, corrupt line skipped) + window.
3. Onboarding flow + first-run flag; try-it step listens for session done.
4. Updater wiring with staging key; idle-wait for install/quit; dry-run vX → vX+1.
5. About (version, licenses via `cargo-about` + `license-checker`).

## Success Criteria
- [ ] Onboarding with an existing key: first Replace in Notepad <2 min (3 testers, timed). Without key: guidance reaches a working free-tier key.
- [ ] Pause stops all hotkeys incl. per-command; survives hotkey edits.
- [ ] History OFF → no file; ON → searchable; file content unreadable without user's DPAPI context; Clear deletes file.
- [ ] Update via staging manifest succeeds; never restarts mid-paste.

## Risk Assessment
- History stores user text locally → off by default, encrypted, warning in Privacy tab.
- Unsigned private beta updates trigger SmartScreen → acceptable for Beta-0 only.
