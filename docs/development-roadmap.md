# Development Roadmap — Windows v1

Plan: `plans/261021-1640-askanywhere-windows-v1/plan.md` (single full-time dev, ~55 dev-days
incl. buffer, no hard deadline). macOS follows as a separate plan.

| # | Phase | Effort | Status |
|---|---|---|---|
| 1 | Foundation scaffold | 2d | Done 2026-10-21 (releases repo deferred to before phase 7) |
| 2 | Spike gate: capture, paste, perf (2a UI gate, 2b capture gate) | 6d | In progress — 2a passed 2026-10-21; 2b next |
| 3 | Core loop | 8d | Pending |
| 4 | Providers and secrets | 5d | Pending |
| 5 | Commands and settings — **Beta-0 cut** (unsigned private beta) | 5d | Pending |
| 6 | Context and per-app rules | 6d | Pending |
| 7 | Product shell (tray, onboarding, history, updater, About) | 5d | Pending |
| 8 | Hardening and release (signed) | 9d | Pending |

## Gates & open decisions

- Gate 2a: **passed 2026-10-21 — continue with Tauri 2** (p95 75 ms, total private WS
  9–26 MB, core 3.9 MB, IME + focus pass). Open: focus after clipboard-path capture (2b).
- Gate 2b: per-app capture/paste rulings; Word/Chrome/Notepad failure → stop or redesign.
- Code-signing vendor: decide before phase 8; blocks public release only.

## Changelog

- 2026-10-21 — Phase 1: cargo workspace, Tauri 2 + Svelte 5 skeleton, hidden popup,
  per-window IPC capabilities, CSP, navigation lock, DLL hardening, `ffi_guard!`,
  `SensitiveText`, rotating logs, CI, docs, proprietary license + `deny.toml`.
- 2026-10-21 — Gate 2a: Ctrl+Alt+Space popup (non-activating show → verified focus, toggle
  hotkey, Esc hides), native title bar without max/min, WebView2 hidden-state hints,
  main-thread watchdog, latency/memory/CPU tools. Decision: Tauri 2.
