# Brainstorm — Modern UI redesign from `context.html`

Date: 2026-10-23 · Status: approved by user · Next: `plans/261023-2030-modern-ui-redesign/`

## Problem / requirements
- Current UI plain (system font, thin borders, light default). User wants `context.html` (dark spotlight card, indigo accent, chips, footer bar) as primary visual reference.
- Must keep: every feature, keymap, security (CSP, IPC ACL, clipboard privacy), performance (< 200 ms show, small WS).
- No unnecessary deps / architecture changes. Production Windows feel. No commit until user approves UI.

## Constraints found (scout)
- Svelte 5 + scoped CSS, tokens in `ui/src/lib/theme.css`, `data-theme` + System/Light/Dark setting.
- CSP `style-src 'self'`, `script-src 'self'`: demo's Tailwind CDN, Lucide CDN, Google Fonts unusable.
- Popup: pre-warmed 460×480, native title bar, shown/focused via raw Win32 (`popup_window`); placement uses real outer size.
- `SessionView` carries no app name (window titles never exposed) → context chip shows capture status, not app.
- Settings/history/onboarding share `settings/settings-form.css`.

## Decisions (user)
| Topic | Choice |
|---|---|
| Popup chrome | Frameless solid card: `decorations:false`, DWM shadow + Win11 round corners, gradient border inside, own drag handle + close |
| Theme | Dark-first from demo + derived light; setting kept |
| Font | Segoe UI Variable (no bundle) |
| Scope | All windows |

## Rejected / dropped
- Transparent acrylic window: perf + Win10 1809 + transparency risk, maybe new dep.
- Keep native title bar: not faithful.
- Demo-only affordances (Attach, model switcher, Expand chat, Space-to-pin): no backing feature.
- Per-code-block copy: `navigator.clipboard` skips history/cloud exclusion tags → privacy regression.
- Content-fit window height: needs Win32 resize changes; empty state fills instead.

## Solution
1. Tokens: zinc dark (`#18181b` card), white-alpha surfaces/borders, indigo accent, indigo→purple→pink gradient; light equivalents; radius 12/8/6; 150 ms motion off under reduced motion.
2. `lib/icon.svelte`: inline Lucide paths (ISC notice added to third-party notices).
3. Popup: header (sparkles drag handle, CONTEXT chip + status + one-line selection, read-only model badge, close) → auto-grow prompt → command chip row (numbers, pinned tint, disabled w/o selection) → answer (bot avatar, demo markdown style, typing dots, error/link cards, empty state) → hints → footer (actions + kbd, default highlighted, Settings Ctrl+,).
4. Settings: left icon sidebar (ARIA tabs, Up/Down added), card groups, switch-styled checkboxes.
5. History + onboarding: same vocabulary; onboarding step indicator.
6. Rust: popup `decorations:false`, `shadow:true`, width 560; `SWP_FRAMECHANGED` at init; popup capability `core:window:allow-start-dragging`.

## Risks
- Frameless focus/activation regression → re-run app matrix manually (user).
- Drag permission widens popup ACL slightly (window move only); close/other window commands stay denied (test).

## Validation
fmt, clippy, cargo tests (ACL), svelte-check, vitest, vite build, release build + installer for visual review.

## Unresolved questions
- None.
