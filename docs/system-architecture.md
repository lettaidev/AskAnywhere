# System Architecture

Status: hotkey → capture → popup → paste works end to end with a stand-in transform
(uppercase); AI providers, settings and tray come later. Sections marked _(planned)_
describe the target design from the v1 plan and are not implemented yet.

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
| `askanywhere-platform` | `ffi_guard!`, DLL hardening, target window identity, capture orchestrator (UIA worker pool, clipboard capture), clipboard snapshot/restore + owner window (delayed rendering), paste, keyboard input + capture key guard, caret, built-in app lists; _(planned)_ keyring | contain product logic |
| `src-tauri` | windows, plugins, IPC commands + capabilities, navigation guard, hotkey manager (busy/stuck rules), capture/paste flows, popup session state; _(planned)_ tray | contain Win32 calls |

## Windows

| Label | Created | Notes |
|---|---|---|
| `popup` | at startup from `tauri.conf.json`, hidden | `visible:false`, native title bar (no max/min), no taskbar, always-on-top, `focus:false`; pre-warmed for < 200 ms show |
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

## Main flow

1. **Hotkey** (`Ctrl+Alt+Space`, main thread): ignored while a capture/paste runs (released
   after 10 s as stuck; run tokens stop a late run from touching a newer one). Record the
   target (foreground hwnd + pid + start time, Store-app content pid, elevation, terminal,
   password edit), arm the key guard (low-level hook swallows typed keys until the popup has
   focus), show the popup without activation at the caret (else cursor).
2. **Capture** (worker): blocklist / elevated / password → unsupported. UIA on a replaceable
   worker (400 ms deadline, 60 s per-app cool-down) unless skip-listed (Chromium/Electron/Qt
   chat apps, VS Code, new Outlook). Fallback: modifiers released → whitelisted clipboard
   snapshot (500 ms, hung-owner and 64 MB checks) → one `SendInput` Ctrl+C (Ctrl+Shift+C in
   terminals) → copy must come from the target → restore while the copy is still the target's.
3. **Ready** (main thread): store result, activate popup (verified), disarm the key guard.
4. **Replace / Insert below** (worker): identity + snapshot while the popup is up (failure →
   popup stays, Copy offered) → hide hands the foreground back → keys up → payload offered by
   our clipboard owner window with delayed rendering (HTML + text, kept out of history/cloud)
   → foreground + focus verified → one `SendInput` batch → restore after the target read it
   (+150 ms) or 3 s, only while we still own the clipboard. Terminals are Copy-only.

Per-app results: `docs/app-compatibility-matrix.md`.
