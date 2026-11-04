---
title: Rewrite README.md
status: done
created: 2026-11-03
---

# Rewrite README.md

Single phase; README.md only (no code, no other docs).

## Decisions (user)

- Audience: both users and developers, restructured in one file.
- Vietnamese guide stays in README, synced 1:1 with the English guide.

## Requirements

- Short intro + status; feature list; no repeated Status run-on.
- EN user guide: install, provider setup, use, popup keys, screen area, tray, settings, uninstall.
- VI guide mirrors EN (fixes drift: Quit button, Settings paragraph, AltGr/JetBrains note in both).
- Dev section: stack, layout, prerequisites, run, checks (match `.github/workflows/ci.yml`),
  build, LNK1104 troubleshooting, logs.
- Docs links + license kept; every link resolves.

## Facts verified against source

- Hotkeys: `src-tauri/src/hotkey_manager.rs`, `hotkey_text.rs` (Ctrl+Alt+Space, Ctrl+Alt+S; AltGr note).
- Popup keys: `ui/src/lib/popup-keymap.ts`.
- Built-ins + default actions: `crates/askanywhere-core/src/builtin_commands.rs`.
- Tray items, left click: `src-tauri/src/tray*.rs`; labels `ui/src/lib/i18n/{en,vi}.json`.
- Settings tabs: `tabs.*` in i18n; Windows 10 1809 check: `src-tauri/windows/nsis-hooks.nsh`.
- Toolchain 1.94.1 (`rust-toolchain.toml`), pnpm 11.9.0 (`package.json`), Node 24 (CI).
- Logs 5 × 1 MB: `crates/askanywhere-core/src/logging.rs`.

## Acceptance

- All claims match the files above; all relative links exist.
- EN and VI guides cover the same points.
