# Phase 3: Docs + verification

## Files
- `README.md` (Run note "app starts hidden"; user guide: launch screen on start / relaunch,
  en + vi sections)
- `docs/system-architecture.md` (windows list, `--autostart` flag), `docs/development-roadmap.md`
  if it tracks shell features

## Verification
- CI set: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
  `cargo test --workspace --locked`, `pnpm -C ui check`, `pnpm -C ui test`.
- Manual (`pnpm tauri dev`): start → screen 3 s; click/Esc closes; second launch re-shows;
  `--autostart` arg → none; popup hotkey still works and pastes into the original app.
- Mandatory `code-reviewer` + `tester` subagents.
