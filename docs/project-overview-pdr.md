# Project Overview & PDR — AskAnywhere

## Problem

Using AI on text means copy → switch to a chat app → paste → prompt → copy back → fix
formatting. AskAnywhere brings the AI to the text, in any app.

## Product

Select text anywhere → **Ctrl+Alt+Space** → compact popup near the caret → built-in/custom
command or free prompt → streaming answer → **Replace / Insert below / Copy** → popup gone.

Priorities, in order: **Fast > Lightweight > Works everywhere > Private > Provider freedom.**

## Scope — Windows v1

- In: capture (UI Automation, clipboard fallback), safe paste with clipboard restore,
  customizable providers in two API formats (OpenAI-compatible, Anthropic-compatible; cloud
  or local, key optional; Gemini via its OpenAI-compatible endpoint), commands + settings, per-app
  rules, history, updater, onboarding, keyboard-only flow, vi + en UI.
- Out (v1): macOS (next plan), Linux, agent behavior, backend/accounts, telemetry,
  PAC/authenticated proxies, preserving original paragraph formatting on Replace.

## Hard requirements

| Area | Target |
|---|---|
| Hotkey → popup visible | p95 < 200 ms |
| Installer | < 15 MB |
| RAM | core process < 50 MB (hard); total incl. WebView2 aim ≤ 100 MB, gate fails > 120 MB |
| Idle CPU / startup | ~0 / < 1 s |
| Safety | never lose clipboard or original text; never paste into the wrong app |
| Privacy | never log user text or keys; network only to the user's provider (on explicit action) and the update manifest; context to AI = app friendly name only |
| OS | Windows 10 1809+ and Windows 11 |

## Acceptance (v1 done)

- Word: select paragraph → hotkey → "Fix spelling & grammar" → Replace → corrected in
  place; prior clipboard byte-identical (whitelisted formats).
- Same flow green or accepted "degrade" in Word, Excel, Outlook, Notepad, Chrome input,
  Zalo, Telegram, VS Code — see [app compatibility matrix](app-compatibility-matrix.md).
- Whole main flow keyboard-only; new user with an API key: install → first Replace < 2 min.
- Automated canary: zero user text / key fragments in logs, settings, exports, WebView2
  data, crash-dump dirs.
- Signed installer + signed updater manifest; uninstall removes data and keys.

## Distribution

Proprietary source (private repo). Installers + `latest.json` on public
`askanywhere-releases` repo. Beta-0 private beta may ship unsigned; public release requires
code signing (vendor to be chosen before hardening phase).
