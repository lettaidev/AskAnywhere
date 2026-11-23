# Phase 2: UI — launch page

## Context
- `ui/vite.config.ts` (one input per window), `ui/onboarding.html` + `ui/src/onboarding/main.ts`
- `ui/src/lib/i18n/*` (en/vi same keys, test), `ui/src/lib/ui-prefs.ts` (`applyTheme`,
  `setLanguage`), `ui/src/lib/theme.css`
- Icon: `src-tauri/icons/app-icon.svg` (imported as URL; CSP `img-src 'self'`)

## Files
- Create `ui/launch.html`, `ui/src/launch/main.ts`, `ui/src/launch/launch-app.svelte`,
  `ui/src/launch/launch-params.ts` + `launch-params.test.ts`
- Modify `ui/vite.config.ts` (add `launch` input), `ui/src/lib/i18n/en.json`, `vi.json`

## Steps
1. `launch-params.ts`: parse `location.hash` → `{ language: LanguagePref, theme: ThemePref,
   hotkey: string | null }`; unknown values → `"system"`, empty hotkey → null.
2. `main.ts`: parse, `setLanguage`, `applyTheme`, mount.
3. `launch-app.svelte`: icon, title `launch.running`, `launch.hotkeyHint` ({hotkey}) when
   present, `launch.trayHint`. Whole page click and Esc → `invoke("close_launch_screen")`.
   No drag region; respects `prefers-reduced-motion` for a short fade-in.
4. i18n: `launch.running`, `launch.hotkeyHint`, `launch.trayHint` in en + vi.

## Tests
- `launch-params.test.ts` (valid, missing, junk, encoded `+` in hotkey).
- i18n key parity test (existing). `pnpm -C ui check`, `pnpm -C ui test`, `pnpm -C ui build`.

## Risks
- CSP: no inline script/style in production → styles in the Svelte component only.
