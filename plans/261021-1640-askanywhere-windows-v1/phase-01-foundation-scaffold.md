---
phase: 1
title: "Foundation scaffold"
status: completed
priority: P1
effort: "2d"
dependencies: []
---

# Phase 1: Foundation scaffold

## Overview
Repo, workspace, Tauri 2 + Svelte 5 skeleton, CI with supply-chain checks, security baseline (IPC scoping, CSP, navigation lock, DLL search hardening, FFI panic guard), redaction primitives, docs skeleton. No product behavior yet.

## Requirements
- Functional: `pnpm tauri dev` launches with a pre-declared hidden popup window; CI green on Windows.
- Non-functional: release build size-optimized; security baseline in place before any window renders untrusted content or code handles user text.

## Architecture
- Cargo workspace: `crates/askanywhere-core`, `crates/askanywhere-platform`, `src-tauri`. `askanywhere-core` has **no** dependency on `windows`/`tauri`.
- Bundle identifier `com.askanywhere.app`. All data/log dirs resolved via Tauri path APIs (`app_data_dir`, `app_local_data_dir`, `app_log_dir`) so NSIS uninstaller "delete app data" covers them. [RT-14][RT-15]
- Popup window declared in `tauri.conf.json`: `visible:false`, `decorations:false`, `skipTaskbar:true`, `alwaysOnTop:true`, `resizable:false`, `focus:false`. Other windows created on demand later.
- **IPC scoping** [RT-4]: `build.rs` lists every app command via `tauri_build::Attributes::app_manifest(AppManifest::new().commands(&[...]))`; one capability file per window label (`popup.json`, later `settings.json`, `onboarding.json`, `history.json`) granting only that window's commands. CI test: invoking a settings-only command from the popup label is denied.
- **CSP** [RT-4]: `default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src ipc: http://ipc.localhost; form-action 'none'; base-uri 'none'; frame-src 'none'`. (Svelte scoped CSS ships as file; `style:` directives use CSSOM, allowed. If a dependency forces inline styles, document why before adding `'unsafe-inline'`.)
- **Navigation lock** [RT-4]: every window's `on_navigation` denies anything not app-origin; external links opened via `tauri-plugin-opener` only after user confirm.
- **DLL hardening** [RT-14]: first line of `main`: `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_APPLICATION_DIR)` + linker `/DEPENDENTLOADFLAG:0x800`.
- **FFI panic guard** [RT-9]: `ffi_guard!` macro (`catch_unwind` + log location only + safe default return) mandatory for every `extern "system"` callback (wndproc, COM, WinEvent hooks). Locks use `parking_lot` (no poisoning).
- Redaction primitives in core: `SensitiveText(String)` with `Debug`/`Display` → `<redacted len=N>`; `secrecy::SecretString` for keys (Debug redacts, no Display).
- Logging: `tracing` + rolling file in `app_log_dir`, level info, 5 × 1 MB. Error values logged via `without_url()` for reqwest errors. [RT-15]

## Related Code Files
- Create: `Cargo.toml`, `rust-toolchain.toml`, `deny.toml`, `.gitignore` (replace Next.js template: `target/`, `node_modules/`, `dist/`, `.env*`, `*.pem`, `*.pfx`, `*.key`)
- Create: `crates/askanywhere-core/{Cargo.toml,src/lib.rs,src/sensitive_text.rs,src/logging.rs}`
- Create: `crates/askanywhere-platform/{Cargo.toml,src/lib.rs,src/ffi_guard.rs}`
- Create: `src-tauri/{Cargo.toml,tauri.conf.json,build.rs,src/main.rs,src/lib.rs,src/navigation_guard.rs,capabilities/popup.json}`
- Create: `ui/{package.json,vite.config.ts,tsconfig.json,svelte.config.js,index.html,src/popup/main.ts,src/popup/popup-app.svelte}`
- Create: `.github/workflows/ci.yml`
- Create: `README.md`, `docs/{project-overview-pdr.md,system-architecture.md,code-standards.md,development-roadmap.md,app-compatibility-matrix.md}`
- Delete: none (keep `.claude/`, `release-manifest.json`)

## Implementation Steps
1. `git init`; replace `.gitignore`; README (purpose, dev setup, docs links).
2. Scaffold Tauri 2 + Svelte 5 + Vite + TS (pnpm); frontend in `ui/`.
3. Workspace + two crates; wire `src-tauri` deps.
4. Release profile: `opt-level="s"`, `lto=true`, `codegen-units=1`, `strip=true`, `panic=unwind`.
5. `tauri-plugin-single-instance`.
6. `SensitiveText` + tests proving `{:?}`/`{}` never contain content.
7. Security baseline: AppManifest + popup capability, CSP, navigation guard, DLL hardening, `ffi_guard!` + test (panicking callback returns default, process survives).
8. CI (windows-latest), all third-party actions pinned by commit SHA [RT-14]: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `cargo deny check`, `pnpm install --frozen-lockfile`, `pnpm audit --prod`, `pnpm -C ui check`, `pnpm -C ui test`, `pnpm tauri build` + print installer size.
9. Docs skeleton: overview/PDR, architecture, code standards (naming, redaction rule, `ffi_guard!` rule, IPC capability rule, no platform code in core), roadmap, compat matrix template.
10. Proprietary repo setup: `LICENSE` (proprietary notice/EULA draft); `deny.toml` license policy rejecting GPL/AGPL/LGPL-static deps; create public `askanywhere-releases` GitHub repo (empty, README only) for installers + `latest.json`. <!-- Updated: Validation Session 1 - proprietary + public releases repo -->
11. Signing vendor **not yet chosen** — decision deadline: before phase 8 starts; public release blocked until decided (Beta-0 ships unsigned). <!-- Updated: Validation Session 1 - signing decided later -->

## Success Criteria
- [x] `pnpm tauri dev` runs; popup exists hidden; nothing visible at launch.
- [ ] CI green incl. `cargo deny` + `pnpm audit`; installer size printed. (all steps pass locally; installer 1.47 MB; CI not run — no remote yet)
- [x] Popup-label invoke of a non-granted command is rejected (test).
- [x] Navigation to external URL blocked (test, pure fn; plugin wiring not integration-tested).
- [x] Redaction + `ffi_guard!` tests pass.
- [x] `cargo tree -p askanywhere-core` shows no direct `windows`/`tauri` deps (transitive `windows-link` via parking_lot is expected).

## Risk Assessment
- Tauri/Svelte template churn → pin versions in lockfiles.
- Strict style CSP may break a UI lib → prefer no UI component libs (YAGNI).
