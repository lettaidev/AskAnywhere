# System Architecture

Status: foundation scaffold. Sections marked _(planned)_ describe the target design from the
v1 plan and are not implemented yet.

## Process & crates

One process (`askanywhere.exe`) hosting Tauri 2 + WebView2.

```
src-tauri (app shell) ──► askanywhere-platform ──► askanywhere-core
        │                       (windows crate)        (no windows/tauri)
        └──────────────► askanywhere-core
ui/ (Svelte, in WebView2) ──IPC (per-window capabilities)──► src-tauri commands
```

| Crate | Owns | Must not |
|---|---|---|
| `askanywhere-core` | redaction (`SensitiveText`), logging; _(planned)_ settings, app rules, commands, prompt, providers, session, history, i18n | depend on `windows` or `tauri` (CI-enforced) |
| `askanywhere-platform` | `ffi_guard!`, DLL hardening; _(planned)_ capture orchestrator, UIA, clipboard, paste, input, caret, keyring | contain product logic |
| `src-tauri` | windows, plugins, IPC commands + capabilities, navigation guard; _(planned)_ hotkey manager, tray | contain Win32 calls |

## Windows

| Label | Created | Notes |
|---|---|---|
| `popup` | at startup from `tauri.conf.json`, hidden | `visible:false`, undecorated, no taskbar, always-on-top, `focus:false`; pre-warmed for < 200 ms show |
| `settings`, `onboarding`, `history` | _(planned)_ on demand | each gets its own capability file |

## Security baseline

- **IPC scoping.** `src-tauri/build.rs` lists every app command in `AppManifest`. Tauri
  generates `allow-<command>` permissions and denies anything a window's capability file
  (`src-tauri/capabilities/<label>.json`) does not grant. The popup can never reach
  settings/secrets commands. Tests: `src-tauri/src/lib.rs`.
- **CSP** (`tauri.conf.json`): `default-src 'self'`, `script-src 'self'`, `style-src 'self'`,
  `connect-src ipc: http://ipc.localhost`, `form-action/base-uri/frame-src 'none'`;
  `freezePrototype` on. Tauri injects the CSP only into assets it serves (release builds). On
  desktop `pnpm tauri dev` loads the Vite server directly, so `ui/vite.config.ts` sends
  `devCsp` (read from `tauri.conf.json`; adds only `style-src 'unsafe-inline'` + HMR
  websocket) as a response header. Vite never inlines assets as `data:` URIs.
- **Navigation lock.** `navigation_guard` plugin applies to every webview: only
  `http(s)://tauri.localhost` / `tauri://localhost` (plus the dev server in debug builds).
  External links will go through a user-confirmed opener _(planned)_.
- **DLL side-loading.** `SetDefaultDllDirectories(SYSTEM32 | APPLICATION_DIR)` is the first
  call in `main` (fail closed); linker `/DEPENDENTLOADFLAG:0x800` covers loader imports.
- **App manifest** (`src-tauri/windows-app-manifest.xml`) is embedded by the linker for all
  targets so test binaries load too.
- **FFI panics.** Every `extern "system"` callback body runs in `ffi_guard!`
  (`catch_unwind` → log location → safe default); so is any plugin callback invoked from a
  Win32 window procedure (e.g. single-instance). The panic hook is installed first in `run()`
  and logs location only.

## Logging

`tracing` → size-rotated file `app_log_dir()/askanywhere.log` (5 × 1 MB), level INFO,
stderr mirror in debug builds. Logging never blocks startup: if the file cannot be opened the
app runs without the file layer; if rotation fails (file held open) it keeps appending to the
current file and retries after 60 s. User text is `SensitiveText` (`Debug`/`Display` print
`<redacted len=N>`); keys will be `secrecy::SecretString`. Data/log paths come only from
Tauri path APIs so the NSIS uninstaller can remove them.

## Main flow _(planned)_

Hotkey (`Ctrl+Alt+Space`) → capture target window identity → UIA selection read (skip-list
for Chromium/Electron) or clipboard Ctrl+C fallback with whitelisted snapshot/restore →
popup near caret → provider stream → Replace/Insert: fresh snapshot → delayed-render
clipboard write → verified foreground → single `SendInput` → restore only if clipboard
unchanged. Details: `plans/261021-1640-askanywhere-windows-v1/phase-02…`.
