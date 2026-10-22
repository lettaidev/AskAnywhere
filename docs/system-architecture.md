# System Architecture

Status: hotkey → capture → popup → AI answer (one OpenAI-compatible provider) → Replace /
Insert below / Copy works end to end; more providers, settings window and tray come later. Sections marked _(planned)_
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
| `askanywhere-core` | redaction (`SensitiveText`), logging, settings store, app rules, built-in commands, prompt builder, OpenAI-compatible provider (HTTP policy, SSE), session state table, Markdown → plain text; _(planned)_ history | depend on `windows` or `tauri` (CI-enforced) |
| `askanywhere-platform` | `ffi_guard!`, DLL hardening, target window identity, capture orchestrator (UIA worker pool, clipboard capture), clipboard snapshot/restore + owner window (delayed rendering), paste, keyboard input + capture key guard, caret, credential store, durable file replace, foreground watch, browser launcher, WebView2 crash watch | contain product logic |
| `src-tauri` | windows, plugins, IPC commands + capabilities, navigation guard, hotkey manager (busy/stuck rules), capture/paste flows, session store + answer stream, provider setup, popup recovery; _(planned)_ tray | contain Win32 calls |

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
  Links in answers open only after a confirm in the popup, via `open_link` (http/https,
  no credentials) → system browser.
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
`<redacted len=N>`); keys are `secrecy::SecretString`. Data/log paths come only from
Tauri path APIs so the NSIS uninstaller can remove them.

## Main flow

1. **Hotkey** (`Ctrl+Alt+Space`, main thread): ignored while a capture/paste runs (released
   after 10 s as stuck; run tokens stop a late run from touching a newer one) or while the
   popup page is not loaded. Record the target (foreground hwnd + pid + start time, Store-app
   content pid, elevation, terminal, password edit), resolve its app rule, arm the key guard
   (low-level hook swallows typed keys until the popup has focus), show the popup without
   activation at the caret (else cursor). Password managers (rule `blocked`) get a notice only:
   no key is sent, nothing is read.
2. **Capture** (worker): elevated / password field → unsupported. UIA on a replaceable worker
   (400 ms deadline, 60 s per-app cool-down) unless the rule says clipboard only
   (Chromium/Electron/Qt chat apps, VS Code, new Outlook). Fallback: modifiers released →
   whitelisted clipboard snapshot (500 ms, hung-owner and 64 MB checks) → one `SendInput`
   Ctrl+C (Ctrl+Shift+C in terminals) → copy must come from the target → restore while the
   copy is still the target's. Text over 20 000 characters is cut (popup warns).
3. **Ready** (main thread): store the result in the session, activate the popup (verified),
   disarm the key guard. Empty selection → "ask anything" (commands off).
4. **Request** (async task): command (Alt+1..9) or prompt → `prompt_builder` (fixed rules +
   command instruction + app name; user text inside `<text-{nonce}>` markers) →
   OpenAI-compatible `/chat/completions` SSE stream. Pieces go to the session and to the popup
   as `session:chunk` events (session id + run); the popup renders sanitized Markdown at most
   every 60 ms. Stop / close / a newer run aborts the task, which drops the HTTP request.
   Follow-up appends the answer and the question to the conversation; Regenerate re-runs it.
5. **Replace / Insert below** (worker): answer → paste text (rewrite commands such as fix,
   shorter, translate: as written, so the user's own Markdown/markup survives; generated
   answers: Markdown markers stripped, HTML-looking text kept) → identity + snapshot while
   the popup is up (failure → back to the result with a notice) → hide hands
   the foreground back → keys up → payload offered by our clipboard owner window with delayed
   rendering (kept out of history/cloud) → foreground + focus verified → one `SendInput`
   batch → restore after the target read it (+150 ms) or 3 s, only while we still own the
   clipboard. If no key reached the target after all (focus moved, clipboard busy), the popup
   comes back with the answer and a notice. Terminals and administrator apps are Copy-only.
   If the user went back to the app while the popup was open, Replace copies instead (the
   selection may have changed). Nothing selected → Insert below pastes at the caret.
6. **Copy**: ordinary clipboard write (no restore), popup hides.

## Session state machine

`askanywhere_core::session_state_table` is authoritative: Capturing → Ready → Streaming →
Done / Failed / Stopped → Applying → closed. Every IPC call and event carries the session id
(the popup's show sequence) and stale ids or runs are dropped, in Rust and in the UI.
Capturing and Applying ignore Esc/close/hotkey; blur closes only Ready, and only when
`close_on_blur` is on. Every hide path clears the session and cancels its request, so a warm
popup never shows previous content.

## Settings and secrets

- `app_data_dir()/settings.json` (`schema_version` 1, serde defaults for new fields), one
  writer at a time: `.tmp` (synced) → previous file copied to `.bak` → `MoveFileExW`
  write-through replace with retries. Unreadable or newer-version files are never
  overwritten: the store runs read-only until the user resets.
- API keys: Windows Credential Manager, generic credential `AskAnywhere/api-key/{provider id}/{origin}`,
  saved for this machine only (no roaming). Bound to the base URL's origin, so a changed URL
  never receives the old key. The popup can save a key (temporary setup form) but no command
  returns one.
- HTTP: reqwest with OS TLS (schannel: Windows certificate store), system proxy, no
  redirects, `http://` only to loopback (never through a proxy), no `user:pass@` URLs,
  connect 10 s, first stream event 30 s, idle 60 s; an answer cut off without `[DONE]` or a
  finish reason is an error. The popup's WebView2 browser shortcuts (reload, print, find,
  zoom) are off.

## Popup recovery

A WebView2 render process that exits or hangs → page reload; a lost browser process → the
popup window is destroyed and rebuilt from `tauri.conf.json`. Captures are refused until the
page reports it has loaded.

Per-app results: `docs/app-compatibility-matrix.md`.
