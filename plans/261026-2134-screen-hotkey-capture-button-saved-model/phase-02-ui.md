# Phase 2 — UI

## Files
| Action | Path |
|---|---|
| modify | `ui/src/lib/ipc.ts` (`ProviderStatus.savedPick`, `captureScreenArea`, `modelPickSave`) |
| modify | `ui/src/popup/popup-session.svelte.ts` (restore + save pick, capture call) |
| modify | `ui/src/popup/popup-app.svelte` (header button; picker binding) |
| modify | `ui/src/lib/icon.svelte` (`scan` icon, lucide) |
| modify | `ui/src/lib/i18n/en.json`, `vi.json` (`popup.captureScreen`) |
| modify | `ui/src/popup/popup-session.test.ts` |

## Steps
1. `PopupSession`: `reset()` → `pick = provider?.savedPick ?? null` (cached provider: warm
   popup shows the saved model at once); `loadProvider()` on `popup-shown` sets pick from
   `savedPick`; on a settings change a pick that is gone → `savedPick` (else null), as today.
   `choosePick(pick)`: sets `pick`, updates cached `provider.savedPick`, calls
   `modelPickSave` (failure logged only; the pick still applies to this popup).
2. `captureScreenArea()`: guard `!view || view.locked || streaming/applying`; calls IPC with
   the session id; errors logged.
3. Header `.side`: icon button (`scan`, 16 px, `icon-button` style) before the model
   picker/badge, title + aria-label `popup.captureScreen`; shown when
   `view && !view.locked && !showSetup`; `disabled={!promptEnabled}`. A `button`, so the header
   drag region ignores it.
4. ModelPicker binding: `bind:pick={() => session.pick, (p) => session.choosePick(p)}`.
5. i18n: en "Capture screen area", vi "Chụp vùng màn hình".

## Result (2026-10-26)
Done. Gates green (svelte-check 0/0, vitest 50; cargo fmt/clippy/test). Review
(`reports/code-review-261026-ui-report.md`): H1 fixed in Rust — a command hotkey's auto-run
(`capture_flow::run_command`) now sends the saved pick, as the header shows. Lows fixed:
provider status loaded at page load (first popup knows the saved model); `loadProvider`
responses ordered by a counter; a late restore never undoes a pick made meanwhile; saving
waits 400 ms so arrowing through models writes once; tests now prove the pick is sent, the
logged save failure, the applying guard and the refusal notice; picker comment. Kept: no
`refused.sessionLocked` string (button hidden while locked; generic fallback).

## Tests
- vitest: reset restores the saved pick; choosePick saves (mock) and updates cache; save
  failure keeps pick; gone saved pick → null.
- `pnpm check`, `pnpm test`.
