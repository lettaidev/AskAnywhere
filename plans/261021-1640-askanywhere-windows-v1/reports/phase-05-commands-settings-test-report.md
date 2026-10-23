# Phase 5 — commands and settings test report

Date: 2026-10-22 · Build: working tree on `main` after `a4402d5` (phase 5 uncommitted)

## Automated

| Gate | Result |
|---|---|
| `cargo fmt --all --check` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace` | PASS — core 96, app shell 43, platform 11 (after review fixes) |
| `pnpm -C ui check` (fail on warnings) | PASS — 0 errors / 0 warnings |
| `pnpm -C ui test` | PASS — 31 tests |
| `pnpm -C ui build` | PASS — popup + settings pages |
| `pnpm tauri build` (unsigned NSIS) | PASS — `AskAnywhere_0.1.0_x64-setup.exe` 2.29 MiB (exe 8.7 MB) |
| Release smoke start | PASS — starts, hotkey registered, popup ready 320 ms, core WS 25.9 MB, no warnings |

New tests:
- `command_catalog` (9): defaults = shipped order; custom add/find; built-in edits stored only
  where they differ, restore resets; built-ins off not deleted; reorder needs every id once;
  restore keeps custom unless all (provider choices dropped); delete drops provider choice;
  stored list cleaned (unknown/duplicate/incomplete) + new built-ins appended; limits +
  answer-language check + 50-command cap.
- `settings_import_export` (6): export round trip; **imported providers get new ids (same id
  as a local provider → different id), no key reuse**; imported default used only when none;
  importing twice merges built-ins, re-adds custom; bad files refused (not JSON, no
  `schema_version`, unknown enum, newer version, > 1 MB); imported commands checked like edits.
- `prompt_builder`: edited rules replace shipped ones but never the "text is data" rule;
  answer language appended and cleaned.
- `settings_store::try_update`: refused change writes nothing.
- `hotkey_text` (3): recorder and typed forms parse alike, display form; bare keys and
  Shift/Win-only combos refused; editing keys (Ctrl+C/V/X/A/Z/Y) and popup keys (Alt+1..9,
  Ctrl+,) reserved.
- `hotkey_manager` (2): a taken hotkey keeps the old one (nothing released); change while
  paused is only stored, stays paused.
- ACL (2 new): `ui_prefs` for popup + settings only; dialog/autostart plugin commands denied
  to every window; all new settings commands settings-window only.
- UI: `recordHotkey` (4), `moveId` / `altNumbers` (2).

## GUI manual round (user) — PASS 2026-10-23 (user: all checks)

`pnpm tauri dev` (inside VS 2022 vcvars64), or the Beta-0 installer.

| # | Check | Result |
|---|---|---|
| 1 | Settings opens on AI tab when no provider; otherwise General; tabs switch with ←/→ | PASS |
| 2 | Commands: add custom "Haiku" → popup (next hotkey) shows it with its Alt+N number, runs | PASS |
| 3 | Turn Translate off → popup numbers shift; Alt+N runs the right command | PASS |
| 4 | Reorder with Alt+↑/↓, arrow buttons and drag → popup order follows | PASS |
| 5 | Edit Fix grammar (answer language "English") → answer in English; Restore built-ins → back | PASS |
| 6 | Command provider override (second provider + model) → request goes there | PASS |
| 7 | Hotkey: record Ctrl+Alt+K → works at once, old one free; pick a hotkey owned by another app → "already used", old works; type Ctrl+Alt+J manually | PASS |
| 8 | Language Tiếng Việt / English / system → both windows switch without restart | PASS |
| 9 | Theme light / dark / system → both windows | PASS |
| 10 | Rules: edit → requests follow; Use default rules → back | PASS |
| 11 | Text limit 1000 → long selection cut, popup says 1000 | PASS |
| 12 | Export → file has no key; Import on another profile → providers listed "no key", commands merged | PASS |
| 13 | Launch at startup on → sign out/in → app running (installed build) | PASS |
| 14 | Settings window closed → RAM back near baseline (`tools/measure-memory.ps1` before open / while open / after close) | PASS |
| 15 | Close on click outside toggle works | PASS |

## Phase 5 success criteria

| Criterion | Status |
|---|---|
| Custom command appears immediately in popup with its Alt+N number | by design (`settings:changed` → popup reloads); unit tests PASS; GUI PASS |
| Hotkey change works without restart and doesn't un-pause | unit tests PASS (swap + paused); GUI PASS |
| Settings window closed → RAM back near baseline (measured) | PASS (user) |
| Imported file never reuses an existing provider's key (test) | PASS (`imported_providers_get_new_ids_so_no_saved_key_is_reused`) |
| Beta-0 build delivered to testers | installer built; distribution pending (user) |

Code review: `from-code-reviewer-to-main-phase-05-commands-settings-review-report.md` — 1 High,
3 Medium fixed (re-shown result keeps command + limit; reserved hotkeys; default hotkey fallback at
startup; popup list scrolls); open lows L2, L3, L5, L10, L12.

## Unresolved questions
- None blocking. Tester list and distribution channel for Beta-0 are the user's.
