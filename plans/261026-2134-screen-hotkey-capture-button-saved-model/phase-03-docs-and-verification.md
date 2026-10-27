# Phase 3 — Docs + verification

## Docs
- `README.md` en/vi: Ctrl+Alt+S, popup button, model remembered.
- `docs/system-architecture.md`: screen-area start paths (hotkey, tray, popup button),
  default hotkey, `popup_model` setting, new IPC commands.
- `docs/development-roadmap.md`: entry.

## Gates
cargo fmt/clippy/test/deny, `pnpm check`, `pnpm test`, `pnpm tauri build` (installer size).

## Manual (release build)
- [x] Ctrl+Alt+S → overlay; Settings → General shows Ctrl+Alt+S (default).
- [x] Notepad → main hotkey → button → overlay (no popup in frozen frame) → area → Insert pastes into Notepad.
- [x] Tray-opened popup → button → result Copy-only.
- [x] Button disabled while streaming; Esc in overlay → no popup, focus back in Notepad.
- [x] Pick model X → new popup on X; restart → X; Auto → Auto. (Removing X in Settings: covered by tests only.)

## Result (2026-10-27)
Docs: README en/vi, system-architecture, roadmap (docs-manager; reviewed, two wrap fixes).
validate-docs: only the known false positives. Gates green; release build OK, installer
4.15 MB. Manual checks: all OK (user). Log: popups after picking `deepseek-v4-pro` sent
explain/ask/translate/summarize with `model=deepseek-v4-pro image=true`; a pick mid-session
switched the next run.
