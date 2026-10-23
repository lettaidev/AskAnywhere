# AskAnywhere

Smart-pen AI for any Windows app: select text → press **Ctrl+Alt+Space** → a compact popup
near the caret runs a command or free prompt against your own AI provider → **Replace**,
**Insert below** or **Copy**. Bring your own API key; no backend, no telemetry.

Status: **pre-alpha** — the core loop works (capture → your AI provider → streamed answer →
Replace / Insert below / Copy). Providers (any OpenAI- or Anthropic-compatible server, cloud or
local, key optional), commands (edit, reorder, custom, own hotkeys), per-app rules, privacy,
hotkey, language, theme and export/import live in the settings window (popup → Settings or
Ctrl+,, or the tray icon). The tray has Pause/Resume, History (opt-in, encrypted, off by
default), About and Quit; a first-run guide sets up the provider. Auto-update comes with the
release pipeline. See
[development roadmap](docs/development-roadmap.md).

## Stack

Tauri 2 · Rust (cargo workspace) · Svelte 5 + Vite + TypeScript · pnpm. Windows 10 1809+ / Windows 11.

```
crates/askanywhere-core/      platform-agnostic logic (never depends on windows/tauri)
crates/askanywhere-platform/  OS integration (Windows impl under src/windows/)
src-tauri/                    app shell: windows, IPC commands + capabilities, plugins
ui/                           Svelte UI (popup, settings, history, first-run guide windows)
docs/                         architecture, standards, roadmap, app compatibility matrix
```

## Development setup

Prerequisites: Rust (version pinned in `rust-toolchain.toml`, installed by rustup),
Node 24, pnpm 11, Visual Studio Build Tools with the **Desktop development with C++**
workload (MSVC + Windows SDK), WebView2 runtime (preinstalled on Windows 11).

```sh
pnpm install --frozen-lockfile
pnpm tauri dev          # app starts hidden (popup window pre-created, not shown)
```

Checks (same as CI):

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm -C ui check
pnpm -C ui test
cargo deny check        # needs `cargo install cargo-deny`
# optional, costs tokens: real provider (env ASKANYWHERE_LIVE_*; see the test file header)
cargo test -p askanywhere-core --test live_provider_test -- --ignored --nocapture --test-threads=1
pnpm tauri build        # NSIS installer in target/release/bundle/nsis/
```

> If linking fails with `LNK1104: cannot open file 'msvcrt.lib'`, the newest Visual Studio
> install has an incomplete C++ toolset. Install the C++ workload there, or run cargo from a
> "x64 Native Tools" prompt of a complete install (e.g. VS 2022 Build Tools `vcvars64.bat`).

Logs: `%LOCALAPPDATA%\com.askanywhere.app\logs\askanywhere.log` (5 × 1 MB, never contains user text).

## Docs

- [Project overview & PDR](docs/project-overview-pdr.md)
- [System architecture](docs/system-architecture.md)
- [Code standards](docs/code-standards.md) — read before contributing (redaction, IPC, FFI rules)
- [Development roadmap](docs/development-roadmap.md)
- [App compatibility matrix](docs/app-compatibility-matrix.md)

## License

Proprietary — see [LICENSE](LICENSE). Installers and update manifests will be published to a
public `askanywhere-releases` repository (not created yet).
