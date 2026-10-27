---
title: Screen hotkey Ctrl+Alt+S, popup capture button, remembered model
status: done
created: 2026-10-26
---

# Screen hotkey Ctrl+Alt+S, popup "Capture screen area" button, remembered model

Three small changes on top of screen-area capture (`../261026-1545-screen-area-capture/`) and
the popup model picker (`../261025-2226-provider-model-list-and-popup-picker/`).

## Decisions (user, 2026-10-26)
1. Asked for `Ctrl+Space+S`: not registrable (Windows global hotkeys = modifiers + one key;
   `hotkey_text::parse` follows that). Chosen: **Ctrl+Alt+S** default. Accepted trade-off:
   on Polish-like layouts AltGr+S ("ś") is taken while the app runs (the reason the old plan
   avoided it). Users who saved their own screen hotkey keep it.
2. Button in the **popup header** only (next to the model picker). Click → popup closes,
   overlay starts; the new popup keeps the old popup's target app (Insert still pastes there;
   a tray-opened popup stays Copy-only).
3. The model picked in the popup is **saved and restored** in every new popup, also after a
   restart. It acts **exactly like a pick** (overrides commands' own models) until the user
   picks Auto. Replaces the old decision "pick lasts for this popup only".

## Phases
| # | Phase | Status |
|---|---|---|
| 1 | [Core + shell: default hotkey, saved pick, capture IPC](phase-01-core-and-shell.md) | done (review fixes applied) |
| 2 | [UI: header button, restore/save pick](phase-02-ui.md) | done (review fixes applied) |
| 3 | [Docs + verification](phase-03-docs-and-verification.md) | done |

Order 1 → 2 → 3.

## Contracts
- `settings.json`: new optional `popup_model: {provider_id, model} | null` (serde default, no
  schema bump; older builds ignore it). Not imported (provider ids change on import); export
  carries it. Cleared when its provider or model is removed.
- `ScreenHotkey` default text `Ctrl+Alt+S` (`screen_hotkey()`); `screen_hotkey: None` → new default.
- IPC (popup only, additive): `capture_screen_area(sessionId)`, `model_pick_save(model)`;
  `ProviderStatus` + `savedPick` (only when still valid). Run commands unchanged.
- No `settings:changed` emit for a pick save (the popup re-renders on it).

## Acceptance
- Fresh install / `screen_hotkey: None`: Ctrl+Alt+S opens the overlay; Settings shows
  "Ctrl+Alt+S" as current and default. Saved custom screen hotkey unchanged. Ctrl+Alt+Shift+Space
  no longer registered unless saved.
- Ctrl+Alt+S held by main/command hotkey → screen hotkey inactive (existing precedence).
- Popup header shows a "Capture screen area" icon button when a session is open and not
  locked/setup; disabled while streaming/applying. Click: popup closes, focus back to the
  target app, overlay starts (after the popup is gone: never in the frozen frame); result
  popup Insert pastes into the original target; tray-opened popup → result Copy-only;
  Esc in overlay → no popup, focus in the target app. Works while hotkeys are paused.
- Pick model X → close → new popup shows X and uses it for commands, prompts, Regenerate,
  follow-ups; restart app → still X. Pick Auto → Auto from then on. X removed in Settings →
  Auto, no error. Settings read-only → pick works for this popup, not saved, no crash.
- Gates: cargo fmt/clippy/test/deny, svelte-check, vitest, release build.

## Out of scope
Real `Ctrl+Space, S` chord (keyboard hook); a keyboard shortcut for the button; capture
buttons in Settings/History; importing the saved pick; per-command model reset UI.
