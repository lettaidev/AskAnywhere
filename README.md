<div align="center">

<img src="docs/assets/logo.svg" alt="AskAnywhere logo" width="128" height="128">

# AskAnywhere

**Smart-pen AI for any Windows app.**
Select text, press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Space</kbd>, and ask **your** AI provider, right next to the caret.

[![CI](https://github.com/lettaidev/AskAnywhere/actions/workflows/ci.yml/badge.svg)](https://github.com/lettaidev/AskAnywhere/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/lettaidev/AskAnywhere?include_prereleases&color=2563eb)](https://github.com/lettaidev/AskAnywhere/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-2563eb.svg)](LICENSE)
![Platform: Windows 10+](https://img.shields.io/badge/platform-Windows%2010%2B-2563eb)
![Built with Tauri 2](https://img.shields.io/badge/built%20with-Tauri%202-2563eb)

[Download](https://github.com/lettaidev/AskAnywhere/releases/latest) ·
[User guide](#user-guide) ·
[Privacy](docs/privacy-statement.md) ·
[Roadmap](docs/development-roadmap.md)

<br>

<img src="docs/assets/screenshot.png" alt="AskAnywhere popup answering a question about selected text in Notepad" width="860">

</div>

---

## Overview

A compact popup appears next to the caret and runs a command or your own question against
your AI provider. Then **Replace** the text, **Insert below** it, or **Copy** the answer.

- **Bring your own API key.** No backend, no telemetry of its own.
- **English and Vietnamese UI.**
- **Status: pre-alpha.** The core loop works end to end. Pushing a `vX.Y.Z` tag builds the
  Windows installer and publishes it; installed apps update themselves (signed with the
  updater key; the installer has no Authenticode signature yet, so SmartScreen warns once).
  See the [development roadmap](docs/development-roadmap.md).

## Features

| | |
|---|---|
| **Any app** | Word, Excel, Outlook, browsers, Google Docs, VS Code, chat apps and more ([compatibility matrix](docs/app-compatibility-matrix.md)). Terminals are Copy only. |
| **Commands** | Ask, Explain, Summarize, Translate, Rewrite, plus your own. Edit, reorder, give each its own hotkey and model. Or type any question, with or without a selection. |
| **Screen area** (<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>S</kbd>) | Drag over part of the screen and ask about it with a vision model. The picture is never saved. |
| **Any provider** | Every OpenAI- or Anthropic-compatible server, cloud or local. You type in the endpoint yourself; the app suggests no provider. |
| **Privacy first** | Per-app rules, privacy controls, opt-in encrypted history (off by default). See the [privacy statement](docs/privacy-statement.md). |
| **Tray app** | Pause hotkeys, history, signed updates. A first-run guide sets up the provider. |

## Contents

[User guide](#user-guide) · [Development](#development) · [Docs](#docs) · [License](#license)

## User guide

### Install

Download `AskAnywhere_x.y.z_x64-setup.exe` from the
[releases page](https://github.com/lettaidev/AskAnywhere/releases/latest) and run it.
No admin rights needed; Windows 10 1809 or newer. The installer is not code-signed yet: if
SmartScreen shows "Windows protected your PC", click **More info → Run anyway**. Later
versions install themselves (tray → "Install update … and restart", or Settings → About).

AskAnywhere has no main window. When you start it (or start it again while it runs), a small
"AskAnywhere is running" screen shows the hotkey for a few seconds; click it to close it
sooner. It does not appear when Windows starts AskAnywhere at login, or while the first-run
guide is open (starting it again then brings the guide to the front).

### Set up a provider

The first-run guide asks for each detail by hand (change them later in Settings → AI):

- **Name** of your choice.
- **API format:** OpenAI-compatible or Anthropic-compatible.
- **Endpoint URL**, complete and used as typed, e.g. `https://host/v1/chat/completions`.
- **API key** (optional, e.g. for a local server).
- **Models:** one or more; one is the default.

### Ask about selected text

1. Select text in any app (or select nothing to just ask a question).
2. Press **Ctrl+Alt+Space**.
3. Pick a command (arrow keys + Enter, or Alt+1…9) or type a question and press Enter.
4. When the answer is ready: **Replace**, **Insert below** or **Copy**.

With several models set up, a model menu at the top of the popup picks one. The pick is
remembered for every new popup, also after a restart, and overrides the commands' own models
until you pick **Auto** (the command's own model, else the default).

Esc closes the popup. **Quit** (next to Settings at the bottom) exits AskAnywhere.

### Popup keys

| Key | Action |
|---|---|
| Alt+1…9 | Run command 1–9 (plain 1–9 while the command list has focus) |
| Enter | Send the question. After an answer: a follow-up if you typed one, else the default action (Translate, Rewrite and typed questions: Replace; Ask, Explain, Summarize: Copy; set per command). After an error: Retry |
| Shift+Enter | New line in the question |
| Ctrl+Enter | Insert below |
| Ctrl+Shift+C | Copy |
| Ctrl+R | Regenerate / Retry |
| Ctrl+, | Settings |
| Esc | Stop while answering, else close |

### Screen area

1. Press **Ctrl+Alt+S** (or tray → **Capture screen area**, or the same button in the popup
   header).
2. Drag over any part of the screen. Esc or right-click cancels.
3. The popup shows a thumbnail. Pick a command or type a question.
4. **Copy** (Enter) or **Insert** at the caret (Ctrl+Enter). Replace is not offered.

- Insert works in the app you started from. It is not offered in terminals, admin apps or
  password fields, nor in a popup opened from the tray (Copy only). The popup header button
  keeps the app, so Insert still pastes there.
- It needs a model that can read images (vision). With another model the popup says "This
  model can't read images"; with several models, pick a vision model in the model menu and
  Retry (the area is kept).
- Capture is refused over apps blocked in Settings → Apps (e.g. password managers).
- The picture stays in memory only and is never saved.
- Change the hotkey in Settings → General. On Polish and similar keyboard layouts, AltGr+S
  can't type its letter while AskAnywhere runs, and JetBrains IDEs use Ctrl+Alt+S for their
  settings; pick another hotkey if either gets in your way.

### Tray icon

Near the clock. Windows 11 may hide it under **^**; drag it onto the taskbar to keep it
visible. Left click opens Settings. The menu has Capture screen area, Settings, Pause hotkeys /
Resume hotkeys, History, About and Quit, plus "Install update … and restart" when a new
version is out.

### Settings

Open from the popup (Settings or Ctrl+,) or the tray. Sections:

- **General:** hotkeys (main and screen area), language, theme, start with Windows, close the
  popup on an outside click.
- **AI:** providers and their models (several per provider, one default), Test connection,
  rules for every command.
- **Commands:** edit, reorder, add your own, own hotkeys and models.
- **Apps:** how AskAnywhere reads from and pastes into each app; block an app.
- **Privacy:** tell the AI the app name or not, UI Automation only (never copy), history (off
  by default, encrypted).
- **Advanced:** export/import settings (API keys are not exported), longest selection sent.
- **About:** updates, privacy, third-party licenses.

### Uninstall

Windows Settings → Apps → AskAnywhere. Tick "Delete the application data" to also remove
settings, history, logs and the saved API keys.

## Development

### Stack and layout

Tauri 2 · Rust (cargo workspace) · Svelte 5 + Vite + TypeScript · pnpm. Windows 10 1809+ /
Windows 11.

```
crates/askanywhere-core/      platform-agnostic logic (never depends on windows/tauri)
crates/askanywhere-platform/  OS integration (Windows impl under src/windows/)
src-tauri/                    app shell: windows, IPC commands + capabilities, plugins
ui/                           Svelte UI (popup, settings, history, first-run guide windows)
tools/                        test, measurement, signing, release and license scripts
docs/                         architecture, standards, roadmap, app compatibility matrix
```

Read [code standards](docs/code-standards.md) before contributing (redaction, IPC, FFI rules).

### Prerequisites

- Rust: version pinned in `rust-toolchain.toml`, installed by rustup.
- Node 24 (as in CI) and pnpm 11 (pinned in `package.json`).
- Visual Studio Build Tools with the **Desktop development with C++** workload (MSVC +
  Windows SDK).
- WebView2 runtime (preinstalled on Windows 11).

### Run

```sh
pnpm install --frozen-lockfile
pnpm tauri dev          # launch screen, then hidden: press Ctrl+Alt+Space or use the tray icon
```

### Checks (same as CI)

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
pnpm -C ui check
pnpm -C ui test
pnpm audit --prod
cargo deny check        # needs `cargo install cargo-deny`
```

CI also checks with `cargo tree` that `askanywhere-core` stays free of windows/tauri
dependencies (see `.github/workflows/ci.yml`).

Optional, costs tokens: test against a real provider (env `ASKANYWHERE_LIVE_*`, see the header
of `crates/askanywhere-core/tests/live_provider_test.rs`):

```sh
cargo test -p askanywhere-core --test live_provider_test -- --ignored --nocapture --test-threads=1
```

### Build

```sh
pnpm tauri build        # NSIS installer in target/release/bundle/nsis/
```

Releases, signing and updater keys: [deployment guide](docs/deployment-guide.md).

### Troubleshooting

- **`LNK1104: cannot open file 'msvcrt.lib'`:** the newest Visual Studio install has an
  incomplete C++ toolset. Install the C++ workload there, or run cargo from an "x64 Native
  Tools" prompt of a complete install (e.g. VS 2022 Build Tools `vcvars64.bat`).
- **Logs:** `%LOCALAPPDATA%\com.askanywhere.app\logs\askanywhere.log` (5 × 1 MB, never
  contains user text).

## Docs

- [Project overview & PDR](docs/project-overview-pdr.md)
- [System architecture](docs/system-architecture.md)
- [Code standards](docs/code-standards.md)
- [Development roadmap](docs/development-roadmap.md)
- [App compatibility matrix](docs/app-compatibility-matrix.md)
- [Privacy statement](docs/privacy-statement.md)
- [Deployment guide](docs/deployment-guide.md)

## License

MIT, see [LICENSE](LICENSE). Installers and update manifests are published on this
repository's [Releases](https://github.com/lettaidev/AskAnywhere/releases) page by the
release workflow. Third-party licenses: Settings → About
(`node tools/third-party-notices.mjs` regenerates the list).
