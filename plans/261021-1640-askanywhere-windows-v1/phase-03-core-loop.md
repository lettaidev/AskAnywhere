---
phase: 3
title: "Core loop"
status: in-progress
priority: P1
effort: "8d"
dependencies: [2]
---

# Phase 3: Core loop

## Overview
Real AI in the loop: settings store, i18n base, app-rule presets (risk class, newline, capture strategy, blocklist), session state machine with session ids, 9 built-in commands, prompt builder, OpenAI-compatible streaming, popup UI with sanitized streaming markdown, all result actions, keyboard-only flow.

## Requirements
- Functional: commands via Alt+1..9 (plain digits only when command list focused) [RT-8]; free prompt; streaming; Replace / Insert below / Copy / Regenerate / Follow-up / Stop; empty-selection "ask anything"; text-too-long warn + truncate; hotkey toggles popup; terminals Copy-only; password-manager blocklist active.
- Non-functional: one UI render throttle (~60 ms); LLM output sanitized; settings writes durable; all UI strings via i18n.

## Architecture
- **Settings store** (moved from phase 5) [RT-6]: `settings.json` in `app_data_dir` with `schema_version: 1`, serde defaults for new optional fields (no migrations framework). Single writer task (all mutations go through one channel). Write: temp → `flush`+`sync_all` → `ReplaceFileW` (write-through) with retries for AV/indexer locks; keep `.bak`. Load failure or newer `schema_version` → use defaults **read-only** (no saves) + notice until user confirms reset. Readers: `RwLock<Arc<Settings>>` snapshot per request.
- **i18n** (moved from phase 7) [RT-6]: `ui/src/lib/i18n/{index.ts,vi.json,en.json}` (`t(key, params)`), Rust `i18n_strings.rs`; every string from day one.
- **App rules presets** (created here, user overrides in phase 6) [RT-6][RT-10]: `AppRule { risk_class: Terminal|Chat|Other, newline_key, capture_strategy, paste_format, pinned_commands, blocked }`. Built-ins: terminals (`WindowsTerminal.exe`, `conhost.exe`, `powershell.exe`, `pwsh.exe`, `cmd.exe`, `wezterm-gui.exe`, `alacritty.exe`) → Terminal (Copy-only; Replace/Insert disabled); `Zalo.exe`, `Telegram.exe` → Chat (Shift+Enter, trailing newlines stripped); `EXCEL.EXE` → Alt+Enter; unknown apps → newline **Shift+Enter**; blocklist: KeePass, KeePassXC, 1Password, Bitwarden, Dashlane, LastPass. Blocklist checked on every entry path (main + per-command hotkeys, tray "Open AI").
- **Session** [RT-8]: monotonic `session_id` on every event/IPC call; stale ids rejected/dropped. State × event table (authoritative, unit + property tested):

| State \ Event | hotkey | Esc | blur | chunk/done/error | apply | target re-focused by user |
|---|---|---|---|---|---|---|
| Capturing | ignore | ignore | ignore | — | — | — |
| Ready | close | close | close if setting on | — | — | — |
| Streaming | close+cancel HTTP | Stop | keep | append/finish | — | mark `session_interacted` |
| Done/Error/Stopped | close | close | keep | drop (stale) | → Applying | mark `session_interacted` |
| Applying | ignore | ignore | ignore | — | ignore | — |

  Close = cancel request + clear UI state before hide (warm popup never shows previous content). Supervised task: on panic/error force-cleanup to Idle and clipboard-restore path. Replace when `session_interacted` → downgrade to Copy + notice [RT-2].
- **Providers** [RT-13]: `enum Provider { OpenAiCompat(..) }` (Anthropic added phase 4; native Gemini dropped from v1 2026-10-22) with `fn stream(&self, req, cancel) -> BoxStream<'static, Result<Delta, ProviderError>>`. reqwest client: rustls, `redirect::Policy::none()`, `http://` only for loopback hosts, reject userinfo in URLs. [RT-3]
- **Secrets** [RT-13]: `keyring` with Windows native store feature enabled, **local** persistence (non-roaming); entry keyed by provider id + origin (`scheme://host:port`) [RT-3]. No trait wrapper.
- **Prompt** [RT-11]: system = global rules + command instruction + app context line; user text wrapped in per-request random delimiter (`<text-{nonce}>…</text-{nonce}>`), occurrences of the nonce tag in user text escaped; rules say content inside is data, not instructions.
- **Markdown**: `to_plain_text(md)` via `pulldown-cmark` (strip markers, raw HTML dropped).
- **UI render** [RT-4]: `marked` + DOMPurify with `ALLOWED_TAGS` = p, br, strong, em, code, pre, ul, ol, li, blockquote, h1–h4, a; `ALLOWED_ATTR` = href only (https/http), `FORBID_ATTR` style; links open via confirm → system browser. Error details and model names rendered as text.
- **IPC**: commands `run_command`, `send_prompt`, `stop`, `regenerate`, `follow_up`, `apply(action)`, `close_popup` (all take `session_id`); events `session:captured|chunk|done|error` (carry `session_id`).
- Minimal provider setup: single OpenAI-compatible provider saved via settings store + keyring; temporary dev-only form inside popup "no provider" state (replaced by shared provider form in phase 4).

### Keymap (popup)
| Key | Ready | Streaming | Done |
|---|---|---|---|
| Alt+1..9 (digits when list focused) | run command N | — | — |
| Enter | send typed prompt | — | apply default action (Terminal: Copy) |
| Ctrl+Enter | — | — | Insert below |
| Ctrl+Shift+C | — | — | Copy |
| Ctrl+R | — | — | Regenerate |
| typing in input | prompt | — | follow-up |
| Esc | close | Stop | close |

Numbering follows global command order; per-app pinning reorders display but numbers stay stable [RT-8].

## Related Code Files
- Create: `crates/askanywhere-core/src/settings/{mod.rs,settings_schema.rs,settings_store.rs}`
- Create: `crates/askanywhere-core/src/app_rules/{mod.rs,app_rule_schema.rs,builtin_app_presets.rs,app_rule_resolver.rs}`
- Create: `crates/askanywhere-core/src/{session.rs,session_state_table.rs,conversation.rs,prompt_builder.rs,builtin_commands.rs,markdown_to_plain_text.rs,text_limits.rs,i18n_strings.rs}`
- Create: `crates/askanywhere-core/src/providers/{mod.rs,provider_error.rs,sse_stream_parser.rs,openai_compatible_provider.rs,http_client_policy.rs}`
- Create: `crates/askanywhere-platform/src/keyring_secrets.rs`
- Create: `src-tauri/src/ipc/{mod.rs,session_commands.rs,session_events.rs}`, `src-tauri/src/app_state.rs`
- Create: `ui/src/popup/{selection-preview.svelte,prompt-input.svelte,command-list.svelte,response-view.svelte,result-actions.svelte,click-to-focus-hint.svelte}`, `ui/src/lib/{ipc-client.ts,markdown-renderer.ts,popup-keymap.ts}`, `ui/src/lib/i18n/{index.ts,vi.json,en.json}`
- Modify: `ui/src/popup/popup-app.svelte`, `src-tauri/src/capture_flow.rs` (evolves from spike), `src-tauri/src/hotkey_manager.rs`, `src-tauri/build.rs`, `src-tauri/capabilities/popup.json`

## Implementation Steps
1. Settings schema/store + tests (round-trip, atomic write, `.bak`, corrupt → read-only defaults, newer schema → read-only).
2. i18n store + dictionaries; Rust string table.
3. App-rule schema, presets, resolver + tests (unknown → Shift+Enter; Terminal → Copy-only; blocklist on all entry paths).
4. Built-in commands (id, vi/en name, emoji, English instruction, default action, translate target param); global rules.
5. Prompt builder + tests (nonce delimiter, escaping, follow-up history, context on/off).
6. SSE parser (split chunks, `[DONE]`, comments) fixture tests; HTTP client policy tests (redirect off, http non-loopback rejected, userinfo rejected).
7. OpenAI-compatible provider + cancellation; timeouts connect 10 s / first token 30 s / idle 60 s.
8. Session state table + property test (random event sequences never reach invalid state, stale ids dropped).
9. Popup UI + keymap + sanitizer config + tests (`<img onerror>`, `<form>`, `style=`, `javascript:` href stripped).
10. Apply actions via `TextPaster` (plain text); Copy writes clipboard, no restore.
11. Empty selection mode; text limit 20 000 chars warn + truncate.
12. WebView2 `ProcessFailed` handler: recreate popup webview; capture refused while UI not alive (ping on show). [RT-9]

## Build slices (decided 2026-10-22)

Decisions (user, 2026-10-22):
- TLS: reqwest `native-tls` (Windows schannel, system certificate store; works behind
  HTTPS-inspecting proxies) instead of rustls.
- API keys: direct Credential Manager calls in `askanywhere-platform` (`CRED_PERSIST_LOCAL_MACHINE`,
  no roaming) instead of the `keyring` crate.
- Newline for unknown apps: Shift+Enter; presets keep Enter for Word, Outlook classic/new,
  Notepad, VS Code.
- 9 built-in commands: Fix spelling & grammar, Improve writing, Make shorter, More
  professional, More friendly, Translate (vi ↔ en auto) → Replace; Summarize, Explain,
  Draft reply → view (Enter copies).
- UI language follows the Windows display language until the phase 5 setting.
- Close on blur (Ready state) setting: default off.
- Paste text (review H2, user 2026-10-22): rewrite commands (default Replace) paste the answer
  as written; generated answers get Markdown stripped (HTML-looking text kept).
- Failed paste after hide (review M6, user 2026-10-22): when no key was sent, the popup comes
  back with the answer.

Deviations (implementation): follow-up history in `prompt_builder::follow_up` (no
`conversation.rs`); Rust sends codes, UI translates (no `i18n_strings.rs`); nonce chosen to be
absent from the texts instead of escaping; TargetFocused also marks Ready; shells
(`cmd`/`powershell`/`pwsh`) detected by console window class, not exe; `paste_format`,
`pinned_commands`, translate-target param deferred to the phases that use them. Review:
`reports/from-code-reviewer-to-main-core-loop-review-report.md`.

Slices (each ends with fmt, clippy `-D warnings` and all tests green):
- A. Core data: settings schema/store (durable replace injected from platform), app-rule
  presets + resolver, built-in commands, Rust strings, text limits, markdown → plain.
- B. AI requests: HTTP policy, SSE parser, OpenAI-compatible stream (cancel, timeouts),
  prompt builder, credential store.
- C. Session: state table + property test, session ids, supervised task, blocklist on entry,
  empty-selection mode, `session_interacted` via foreground events.
- D. Popup UI: i18n, components, keymap, marked + DOMPurify, 60 ms throttle, dev provider form.
- E. Actions: Replace / Insert below (plain text) / Copy / Regenerate / Follow-up / Stop;
  WebView2 `ProcessFailed` → recreate popup.
- F. Review, tests, docs; manual round (user).
- G. Live API validation (decided 2026-10-22): real provider via DeepSeek's OpenAI-compatible
  endpoint (`https://api.deepseek.com`, `deepseek-flash`); Anthropic-format DeepSeek waits for
  the phase 4 adapter. `crates/askanywhere-core/tests/live_provider_test.rs` (`#[ignore]`,
  env `ASKANYWHERE_LIVE_BASE_URL` / `_MODEL` / `_API_KEY`): answer, regenerate, follow-up
  history, cancel mid-stream, 401/400/connect/timeout errors then recovery. GUI checklist
  (Replace / Insert below / Copy / Stop / Esc-close) run by the user against the same provider.
## Success Criteria
- [ ] Notepad + Word: Fix grammar → Replace end to end (Ollama + OpenAI key).
- [ ] Stop keeps partial; Regenerate new answer; follow-up uses history; closing mid-stream cancels HTTP.
- [ ] Previous session content never visible on next show (first-frame check).
- [ ] Keyboard-only flow; typing "5 ideas" in input never runs a command.
- [ ] Windows Terminal: only Copy offered; KeePassXC: hotkey → toast only, clipboard unchanged.
- [ ] Unit/property tests green: settings, app rules, prompt, SSE, HTTP policy, session table, sanitizer, markdown-to-plain.

## Risk Assessment
- Streaming markdown re-render cost → single 60 ms throttle; measure before adding more.
- Models ignoring "no preamble" → strong rule; post-filter YAGNI.
- `session_interacted` false positives (user clicks target briefly) → downgrade is Copy + notice, never data loss.
