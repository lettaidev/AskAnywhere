# Brainstorm Report — AskAnywhere Architecture & v1 Scope

- Date: 2026-10-21
- Status: design approved by user
- Modes: none (no --html / --wiki)
- Codebase: greenfield (only ClaudeKit scaffolding; no README/docs/source; not a git repo; `.gitignore` is a Next.js template → replace)

## 1. Problem & requirements (condensed)

Smart-pen AI in any app: select text → hotkey → compact popup near caret → built-in/custom command or free prompt → streaming answer → Replace / Insert below / Copy → popup gone. BYO API key, no backend, no telemetry, no agent behavior.

Priority order: Fast > Lightweight > Works everywhere > Private > Provider freedom.

Hard targets (§7): hotkey→visible <200 ms · installer <15 MB · idle RAM <50 MB (restated below) · idle CPU ~0 · startup <1 s · never lose clipboard/original text · never paste into wrong app · never log user text/keys.

Done = Word paragraph fix+Replace with clipboard intact; same flow in Word, Excel (cell edit), Outlook, Notepad, Chrome input, Zalo, Telegram, VS Code; keyboard-only; new user productive <2 min.

## 2. Decisions (user-confirmed)

| Topic | Decision |
|---|---|
| Stack | Tauri 2 + Rust core, thin Svelte 5 UI |
| Default hotkey | **Ctrl+Alt+Space** (spec's Ctrl+Shift+Space steals Word NBSP, Excel select-sheet, VS Code param hints) |
| Round scope | M0 spike gate (~1 wk) → Windows v1 (M1–M4). macOS next round; core kept portable |
| Signing | Buy code signing before public release; unsigned only for private beta |
| RAM target | Core process <50 MB (hard). Total incl. WebView2 measured & reported, aim ≤100 MB |

## 3. Approaches evaluated (stack)

| | A. Tauri 2 + Rust ⭐ chosen | B. Rust + Slint | C. .NET WPF (Win-only) |
|---|---|---|---|
| Installer | ~4–8 MB | ~5–8 MB | ~2–5 MB (.NET Fx 4.8 preinstalled) |
| RAM | core 20–30 MB; total 60–100 MB w/ WebView2 | 15–30 MB | 40–60 MB |
| Popup <200 ms | yes (pre-warmed) | yes | yes |
| Streaming markdown / theme / i18n | easy | custom renderer needed | medium |
| Vietnamese IME | Edge-grade | good, needs verification | very good |
| mac / Linux | yes / yes | yes / yes | rewrite |
| Dev speed | fastest | slower UI | fast Win, 2nd codebase later |

Rationale: all hard logic in Rust core → UI layer swappable to B if M0 RAM numbers unacceptable. Electron/Flutter rejected (size/RAM).

## 4. Hard truths surfaced (risks baked into design)

1. **Capture/paste = the product.** Clipboard simulation is only near-universal method. Hazards:
   - Held hotkey modifiers → injected Ctrl+C arrives as Ctrl+Shift+C / Ctrl+Alt+C (Chrome DevTools etc). Must wait for modifier release or send key-ups first.
   - Terminals: Ctrl+C w/o selection = SIGINT. Detect terminals → Ctrl+Shift+C or skip.
   - VS Code: empty selection copies whole line → "nothing selected" undetectable via clipboard; UIA first, per-app rule.
   - Win+V history / cloud clipboard pollution → mark temp writes with `ExcludeClipboardContentFromMonitorProcessing` / `CanIncludeInClipboardHistory=0`.
   - "Never lose clipboard" realistically = restore every snapshot-able format; delayed-rendered formats (large Excel copies) need size cap + notice.
2. **Hotkey conflict warning** only detects global `RegisterHotKey` collisions, not app-local shortcuts. Say so in UI.
3. **WebView2 RAM**: ~60–120 MB across processes; mitigate via `MemoryUsageTargetLevel=Low` / `TrySuspend` when hidden; only popup pre-warmed.
4. **200 ms ordering**: copy must happen while source app focused → show popup non-activating (`SW_SHOWNOACTIVATE`), capture, then activate. Clipboard capture in Word/Excel can take 50–300 ms → preview fills async.
5. **Elevated apps**: UIPI blocks SendInput. v1 = detect + notice. Later option: uiAccess (signed + Program Files).
6. **Unsigned builds** → SmartScreen + AV heuristics (keystroke injection + clipboard + global hotkey). Breaks 2-min onboarding → signing required pre-release.
7. **Privacy**: send app friendly name only, never window title (contains doc names / email subjects).
8. **Blocklist** is per-process only; blocking a bank site inside Chrome would require reading URLs → out of scope, documented.
9. **Insert below newline is per-app**: default Enter; Zalo/Telegram Shift+Enter (Enter sends message); Excel cell Alt+Enter.

## 5. Final architecture

```
┌──────────── Tauri app (1 process + WebView2) ──────────────┐
│ UI (Svelte 5): popup · settings · onboarding               │
│        ▲ events (stream chunks) / invoke (commands)        │
│ Rust core                                                  │
│  hotkey    RegisterHotKey; per-command hotkeys             │
│  context   foreground HWND, process → app id, blocklist    │
│  capture   trait TextCapture { UIA → clipboard fallback }  │
│  paste     clipboard snapshot/restore, focus+verify, keys  │
│  providers anthropic | openai-compat | gemini (reqwest+SSE)│
│  commands  built-in + custom, prompt assembly, global rules│
│  settings  JSON in %APPDATA%; secrets → keyring crate      │
│  history   opt-in, JSONL capped, OFF by default            │
│  platform/windows/*  (platform/macos/* next round)         │
└────────────────────────────────────────────────────────────┘
```

- Only popup window pre-warmed; settings/onboarding created on demand, destroyed on close.
- Platform-specific code behind traits (capture, paste, context, caret locator) → mac/Linux = new impls.
- Providers: no SDKs; 3 thin adapters (OpenAI-compat covers Ollama, LM Studio, OpenRouter), unified stream + cancel; error mapping → plain-language (invalid key, quota, offline, timeout, model not found).
- Secrets: `keyring` crate → Windows Credential Manager / macOS Keychain / Linux Secret Service. Never in settings JSON, export, or logs.
- Updates: tauri-plugin-updater, signed manifest on GitHub Releases (no own backend).
- i18n: vi (default) + en.

### Main flow
1. Hotkey → record foreground HWND + process. Blocklisted → silent toast, stop.
2. Show popup non-activating at caret: `GetGUIThreadInfo` caret → UIA selection bounding rect → mouse. Clamp to monitor work area, per-monitor DPI v2.
3. Capture: UIA TextPattern (~50 ms budget) → else wait modifier release, snapshot all clipboard formats, Ctrl+C (Ctrl+Shift+C in terminals), wait `GetClipboardSequenceNumber` change, read, restore. Temp writes excluded from history.
4. Activate popup, fill preview; empty → "ask anything" mode.
5. Stream response; network drop keeps partial + Retry; Stop cancels request. Follow-up keeps conversation until popup closes.
6. Replace / Insert: restore focus to target HWND, **verify foreground == target**, set clipboard → Ctrl+V → restore user clipboard ~300 ms later. Target gone/unfocusable → result left in clipboard + toast. Insert newline key per app.
7. Paste format: plain text (markdown stripped via pulldown-cmark) default; Word/Outlook default rich (CF_HTML + CF_UNICODETEXT); per-app override.

## 6. Milestones

| # | Milestone | Exit criteria |
|---|---|---|
| **M0** | Spike (~1 wk, gate) | Capture+Replace works in Word, Excel cell, Outlook, Notepad, Chrome input, Zalo, Telegram, VS Code; clipboard restore verified for text/image/files/rich; hotkey→visible p95 <200 ms; idle CPU ~0; RAM core/total measured on Win10 + Win11; Unikey + EVKey Telex/VNI typing in popup. **Total RAM >120 MB after low-mem mode → re-evaluate Slint UI.** |
| M1 | Core loop | hotkey, popup, 9 built-in commands, 1 provider, Replace/Insert/Copy/Regenerate/Follow-up/Stop, keyboard-only |
| M2 | Providers + settings | 3 adapters, test connection, per-command model, keychain, command CRUD/reorder/enable/reset, global AI rules, import/export w/o keys, hot-swap provider w/o restart |
| M3 | Context & product | per-app rules, blocklist, per-command hotkeys, history (opt-in), tray menu, onboarding w/ sample text, vi/en, updater |
| M4 | Hardening & release | all §8 edge cases, elevated-app notice, multi-monitor/DPI matrix, §7 perf validation, signed NSIS installer |
| Next | macOS | AX capture + Cmd+C fallback, Accessibility permission detection flow, Keychain, Carbon hotkey |

## 7. Success metrics / validation

- Per-app compatibility matrix (capture method, replace, insert, clipboard restore) kept as living doc; all 8 target apps green.
- Perf harness: hotkey→visible p95, first-token latency (provider-dependent, report separately), idle CPU over 10 min, RAM core/total after 1 h idle.
- Clipboard-integrity test: pre-seed text/image/file-list/HTML → run flow → byte-compare restored formats.
- Log audit: grep logs for sample text + key fragments → zero hits.
- Onboarding usability: fresh Windows VM, install → first successful Replace < 2 min.

## 8. Next steps

1. `/ck:plan` with this report → phased plan (M0 first, gated).
2. Replace `.gitignore`, `git init`, create README + `docs/` (architecture, code standards, compat matrix).
3. Procure signing option early (lead time for OV/EV validation).

## Unresolved questions

- Signing vendor/type (OV cert vs EV vs cloud signing service) & eligibility for an individual/company in Vietnam — confirm before M4.
- Exact app IDs for Zalo/Telegram/Outlook (new Outlook is WebView2-based vs classic Win32) → behavior may differ; verify in M0.
- Minimum Windows 10 build (WebView2 preinstalled only on newer builds; older needs bootstrapper → installer size impact).
- Text length limit default (chars vs estimated tokens; per-model context window?).
