# Phase 1 — Tokens, icons, frameless popup shell

## Files
- `ui/src/lib/theme.css` — new token set (dark-first + light), base controls, reduced motion.
- `ui/src/lib/icon.svelte` (new) — inline Lucide paths.
- `tools/third-party-notices.mjs` / generated notices — Lucide ISC entry.
- `src-tauri/tauri.conf.json` — popup `decorations:false`, `shadow:true`, width 560, height 520.
- `src-tauri/src/popup_window.rs` — `SWP_FRAMECHANGED` once at `init`.
- `src-tauri/capabilities/popup.json` — `core:window:allow-start-dragging`.
- `src-tauri/src/ipc_acl_tests.rs` — popup still denied `plugin:window|close`.
- `docs/code-standards.md`, `docs/system-architecture.md` — popup frame note.

## Risks
Frameless focus regressions → manual app-matrix rerun. Rollback: revert conf + init.
