---
title: Modern UI redesign from context.html
status: in-review
created: 2026-10-23
---

# Modern UI redesign

Design: `../reports/brainstorm-261023-2030-modern-ui-redesign-report.md`. No commit until user approves UI.

| # | Phase | Status |
|---|---|---|
| 1 | [Tokens, icons, frameless popup shell](phase-01-tokens-icons-frameless-popup.md) | done |
| 2 | [Popup layout](phase-02-popup-layout.md) | done |
| 3 | [Settings, history, onboarding restyle](phase-03-tool-windows-restyle.md) | done |
| 4 | [Verify + review build](phase-04-verify-review-build.md) | automated gates done; user visual review + app-matrix rerun pending |

## Acceptance
- Popup visually follows `context.html` (card, header/context chip, chip row, answer, footer) in dark; coherent light.
- All features, keymap, a11y roles, CSP, IPC ACL unchanged except popup drag permission.
- All gates green; installer built for review.

## Follow-up fixes (after user test)
- Insert below typed "v" in Windows 11 Notepad: Ctrl+V sent in the same `SendInput` batch right behind Enter. Pre-existing (log: fails in Notepad with old UI too), not from redesign. Fix: newline batch → 100 ms → focus re-check → Ctrl+V; new outcome `LineBreakOnly` reopens popup with notice. Verified in real app: Notepad, Word, Edge, focus-stealing WinForms box.
- Prompt not focused on show (pre-existing): focus when it appears / re-enables.
- Review (`../reports/code-review-261023-insert-below-and-redesign-report.md`): header drag region `deep` (icons drag), stopped-empty answer keeps Regenerate, hard-coded colors → tokens, tooltip capped, docs.

- Popup footer Quit button (user request): left of Settings, same path as tray Quit (`quit_app` → `app_quit::quit`, popup-only grant). Verified in release build: button found idle + with answer, click → popup closes, focus back to Notepad, process exits, clipboard untouched.

## Deviations from design
- Popup 600×500 (not 560): Vietnamese action footer fits one line; footer keys as glyphs (↵, ⇧).
- No show animation on the popup (would delay first visible content); answer rises in instead.
