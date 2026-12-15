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
  customizable providers in two API formats (OpenAI-compatible, Anthropic-compatible; typed by
  hand with a complete endpoint URL; cloud or local, key optional; no presets), commands + settings, per-app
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

- Word: select paragraph → hotkey → "Rewrite" → Replace → rewritten in place; prior
  clipboard byte-identical (whitelisted formats).
- Same flow green or accepted "degrade" in Word, Excel, Outlook, Notepad, Chrome input,
  Zalo, Telegram, VS Code — see [app compatibility matrix](app-compatibility-matrix.md).
- Whole main flow keyboard-only; new user with an API key: install → first Replace < 2 min.
- Automated canary: zero user text / key fragments in logs, settings, exports, WebView2
  data, crash-dump dirs.
- Signed installer + signed updater manifest; uninstall removes data and keys.

## Distribution

Open source (MIT), public repo `lettaidev/AskAnywhere`. Installers + `latest.json` on the
same repo's Releases page, published automatically from a `v*` tag. Releases ship without
Authenticode until a signing vendor is chosen (SmartScreen warns on first install); updates
are always verified with the minisign updater key.
