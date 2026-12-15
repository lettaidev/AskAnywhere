# Development Roadmap — Windows v1

Plan: `plans/261021-1640-askanywhere-windows-v1/plan.md` (single full-time dev, ~55 dev-days
incl. buffer, no hard deadline). macOS follows as a separate plan.

| # | Phase | Effort | Status |
|---|---|---|---|
| 1 | Foundation scaffold | 2d | Done 2026-10-21 (releases repo deferred to before phase 7) |
| 2 | Spike gate: capture, paste, perf (2a UI gate, 2b capture gate) | 6d | Done 2026-10-22 (2a: Tauri 2; 2b: all apps support, terminals Copy-only) |
| 3 | Core loop | 8d | Done 2026-10-23 |
| 4 | Providers and secrets | 5d | Done 2026-10-23 |
| 5 | Commands and settings — **Beta-0 cut** (unsigned private beta) | 5d | Done 2026-10-23 (tester distribution: owner action) |
| 6 | Context and per-app rules | 6d | Done 2026-10-23 |
| 7 | Product shell (tray, pause, Quit, onboarding, history, About) | 4d | Done 2026-10-23 (updater + license list moved to phase 8) |
| 8 | Hardening and release (signed) | 9d | In progress (updater, installer, uninstall cleanup, automatic release workflow built; releases ship without Authenticode until a vendor is chosen; VM runs pending) |

## Gates & open decisions

- Gate 2a: **passed 2026-10-21 — continue with Tauri 2** (p95 75 ms, total private WS
  9–26 MB, core 3.9 MB, IME + focus pass).
- Gate 2b: **passed 2026-10-22** — every matrix app support (Word, Excel, Outlook classic/new,
  Notepad, Chrome/Edge, Google Docs, Zalo, Telegram, VS Code); terminals Copy-only; elevated
  targets refused. See `docs/app-compatibility-matrix.md`.
- Code-signing vendor: not chosen; releases ship without Authenticode meanwhile (set `ASKANYWHERE_SIGNING_PROVIDER` once chosen).

## Changelog

- 2026-10-21 — Phase 1: cargo workspace, Tauri 2 + Svelte 5 skeleton, hidden popup,
  per-window IPC capabilities, CSP, navigation lock, DLL hardening, `ffi_guard!`,
  `SensitiveText`, rotating logs, CI, docs, license (proprietary then; MIT since going open source) + `deny.toml`.
- 2026-10-21 — Gate 2a: Ctrl+Alt+Space popup (non-activating show → verified focus, toggle
  hotkey, Esc hides), native title bar without max/min, WebView2 hidden-state hints,
  main-thread watchdog, latency/memory/CPU tools. Decision: Tauri 2.
- 2026-10-22 — Gate 2b: UIA + clipboard capture (key guard, whitelisted snapshot/restore,
  history/cloud exclusion tags), delayed-render paste with verified foreground and restore
  after the target's read, clipboard-watcher settle wait, Copy-only terminals, app matrix pass.
- 2026-10-26 — Screen area capture: Ctrl+Alt+Shift+Space or tray "Capture screen area", drag
  an area, popup with thumbnail → Copy / Insert; needs a vision model; picture kept in memory
  only. Plan `plans/261026-1545-screen-area-capture/`: phases 1–4 done, phase 5 (verification)
  pending.
- 2026-10-26 — Screen area: default hotkey Ctrl+Alt+S (old default moved, custom kept); popup
  header "Capture screen area" button (keeps the target app); the popup's model pick is saved
  and starts every new popup, also after a restart, until Auto is picked.
- 2026-10-27 — Manual provider config: provider presets removed (no suggestions, no Gemini
  link); endpoint URL is complete and used as typed (`base_url` → `endpoint_url`, settings
  schema 1 → 2); Test connection = one small chat request, no `/models` listing; onboarding
  loses `open_link`. Providers of earlier builds are dropped with their API keys at start (not
  migrated; re-enter by hand). Plan `plans/261027-1437-manual-provider-endpoint-url/`.
- 2026-11-23 — Launch screen: a manual start (or a second launch) shows "AskAnywhere is
  running" with the hotkey for 3 s; not on Windows startup (new `--autostart` flag on the Run
  entry) or while the first-run guide is open (a second launch brings it to the front). Plan
  `plans/261123-1443-launch-screen/`.
