# Phase 1: Shell — launch window, autostart flag, second launch

## Context
- `src-tauri/src/lib.rs` (`run()` setup, single-instance callback, `configure` handlers)
- `src-tauri/src/tool_window.rs` (on-demand window pattern, `spawn_open`, browser shortcuts off)
- `src-tauri/src/onboarding_window.rs` (`wanted`, close command pattern)
- `src-tauri/src/ipc_acl_tests.rs`, `src-tauri/capabilities/*.json`
- `tauri-plugin-autostart` 2.7: `Builder::arg`, `enable()` rewrites the HKCU Run value.

## Files
- Create `src-tauri/src/launch_screen.rs`
- Create `src-tauri/capabilities/launch.json` (`allow-close-launch-screen` only)
- Modify `src-tauri/src/lib.rs`, `src-tauri/src/tool_window.rs` (extract shortcut-off helper),
  `src-tauri/src/ipc_acl_tests.rs`

## Steps
1. `launch_screen.rs`:
   - `LAUNCH_LABEL = "launch"`, `AUTOSTART_FLAG = "--autostart"`, `SHOW_FOR = 3 s`.
   - `is_autostart(args: impl IntoIterator<Item = OsString>) -> bool` (pure, tested).
   - `show(app)` (never on main thread): build fragment `lang=…&theme=…[&hotkey=…]`
     (form-urlencoded via `tauri::Url`; hotkey only if `is_registered() && !is_paused()`).
     Existing window → reuse (show, no focus). Else `WebviewWindowBuilder` `launch.html#…`:
     ~360×200, no decorations, shadow, always on top, skip taskbar, not resizable/
     maximizable/minimizable, `focused(false)`, centered. Browser shortcuts off.
   - Auto-close: static `Mutex<u64>` show number held over lookup + build + timer start; each `show` bumps it and spawns a 3 s sleep that
     closes the window only if the generation still matches (second launch restarts timer).
   - `#[tauri::command] async fn close_launch_screen(app)` closes the window (async: see
     `close_onboarding`).
2. `lib.rs`:
   - Register module, add `close_launch_screen` to `generate_handler!`.
   - Autostart plugin: `Builder::new().arg(AUTOSTART_FLAG)`.
   - Setup, after tray + onboarding decision: if onboarding not opened and
     `!is_autostart(args_os)` → `tool_window::spawn_open(app, launch_screen::show)`.
   - (Dropped after review: no rewrite of existing Run entries.)
   - Single-instance callback: `spawn_open(app, launch_screen::second_launch)` (guide to front
     if open, else launch screen) unless argv has the flag.
3. `tool_window.rs`: extract `disable_browser_shortcuts(&WebviewWindow)`; reuse in both.
4. ACL tests: `LAUNCH_ONLY = ["close_launch_screen"]`; launch window allowed it; other windows
   denied it; launch window denied every POPUP/SETTINGS/HISTORY/ONBOARDING/SHARED command.

## Tests
- Unit: `is_autostart` (flag present / absent / uninstall flag / other args).
- ACL tests above. `cargo test --workspace`, clippy, fmt.

## Risks
- Webview build on main thread deadlocks → always via `spawn_open`.
- Focus steal would change foreground tracking → `focused(false)`, no `set_focus`.
- Last-window exit: popup always exists (and rebuild guard covers its gap).
- Rollback: remove module + capability + the two `lib.rs` call sites; Run entry with the
  extra flag stays harmless (unknown args ignored).
