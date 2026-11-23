---
title: Launch screen ("AskAnywhere is running")
status: done
created: 2026-11-23
---

# Launch screen

Today the app starts with no window (popup is built hidden; only the tray icon shows, and
Windows 11 may hide that under ^). A second launch is ignored silently. Users can't tell it
started.

## Decisions (user, 2026-11-23)
1. Shown on **manual launch only**: not on Windows autostart (new `--autostart` flag on the
   Run entry), not when the first-run guide opens (the guide already shows it started).
2. **Webview splash**: new page `launch.html`, small frameless always-on-top window, app
   theme + en/vi text. Language, theme, hotkey passed in the URL fragment (no `ui_prefs`).
3. **Second launch** while running → show the launch screen again.
4. **No setting** to turn it off.

## Phases
| # | Phase | Status |
|---|---|---|
| 1 | [Shell: window, autostart flag, second launch](phase-01-shell-launch-window.md) | done (review fixes applied) |
| 2 | [UI: launch page](phase-02-ui-launch-page.md) | done (review fixes applied) |
| 3 | [Docs + verification](phase-03-docs-and-verification.md) | done |

Order 1 → 2 → 3 (2 depends on the fragment format from 1).

## Acceptance criteria
- Manual start (double-click, Start menu, installer "Run"): launch screen appears centered on
  the primary monitor ~≤1 s after start, shows icon, "AskAnywhere is running", the main
  hotkey ("Press Ctrl+Alt+Space in any app") and a tray hint; closes itself after 3 s or on
  a click (no Esc: the window is never focused).
- Hotkey line omitted when the main hotkey is not registered or paused (tray hint stays).
- Autostart start (`--autostart`): no launch screen. No migration of older Run entries.
- First-run guide opens → no launch screen; second launch while it is open → guide to front.
- Second launch → launch screen (re)shown, timer restarts; never two windows.
- Splash never takes focus on show (foreground tracking / target app unchanged); popup,
  hotkeys, tray, onboarding unchanged. Closing it never ends the app.
- Launch window's capability grants only `close_launch_screen`; ACL test proves it.
- en + vi strings, light/dark/system theme.
- All CI checks pass (fmt, clippy -D warnings, cargo test, ui check, ui test).

## Out of scope
Settings toggle, progress/loading states, native (non-webview) splash, toast notification,
showing it after hotkey pause/resume or update install beyond the normal restart.

## Contracts
- New IPC command `close_launch_screen` (launch window only). New capability `launch.json`.
- New CLI flag `--autostart` (Run entry only). `uninstall_cleanup` first-arg check unchanged.
- No settings schema change. No change to existing IPC commands.

## Review outcome (2026-11-23)
- Fixed: two concurrent shows could build two windows (one unclosable) → one lock over
  lookup + build + timer start and the timer's compare-and-close.
- Dropped: rewriting existing Run entries at start (plugin `enable()` writes HKLM when
  elevated). User: no users yet → no migration needed; dev machines toggle the setting once.
- Changed (user): second launch while the guide is open brings the guide to the front.
- Dropped Esc (window never has focus); `closeLaunchScreen` wrapper in `ui/src/lib/ipc.ts`.
- Residual: a second launch within the few ms of the window's own close can end with no
  window (the label is still registered while it is destroyed). Accepted.
- Known, pre-existing: `askanywhere-core` `providers::tests` fail nondeterministically on this
  machine (also on a clean tree; crate untouched). Not tracked anywhere yet.
- Pre-existing, out of scope: Settings' start-with-Windows toggle (plugin Dynamic mode) writes
  HKLM Run when the app runs elevated.
- Reports: `../reports/from-code-reviewer-to-main-launch-screen-review-261123-1500-launch-screen-report.md`,
  `../reports/from-tester-to-main-launch-screen-test-261123-1500-launch-screen-report.md`.
