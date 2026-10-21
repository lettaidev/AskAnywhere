# Phase 1 Foundation Scaffold — Code Review

Date: 2026-10-21 · Reviewer: code-reviewer · Advisory only (no code changed)

## Scope
- Files: all untracked non-plan files (root configs, 2 crates, src-tauri, ui, CI, docs, LICENSE). ~1.1k LOC hand-written.
- Method: read all files; verified behaviour against vendored sources in `~/.cargo/registry` (tauri 2.12.4, tauri-build 2.7.3, wry 0.57.0, tauri-plugin-single-instance 2.5.4); `gh api` check of action SHAs; ran `pnpm audit --prod` (clean), `cargo tree -p askanywhere-core`, simulated CI guard under `bash -eo pipefail`.
- Not verified: `ui/dist` output (blocked by scout hook), first real CI run (nothing pushed).

## Overall
Solid, scoped, matches spec closely. No Critical/High. Main issues: one fail-open CI guard, log writer that can silently stop logging / block startup, and `devCsp` being dead config on desktop (doc claims otherwise). Rest is Low hygiene.

## (a) Spec compliance

| Item | Status |
|---|---|
| Workspace 3 members, core has no windows/tauri | OK (`cargo tree` -> only `windows-link` via parking_lot_core; not `windows`) |
| Bundle id, log dir via `app_log_dir()` | OK (`lib.rs:31`) |
| Popup flags visible/decorations/skipTaskbar/alwaysOnTop/resizable/focus | OK (`tauri.conf.json:15-27`) |
| AppManifest + per-window capability + ACL test | OK. Both directions tested (popup allowed; other label denied; popup denied `plugin:window|close`). Settings-only cmd test substituted: justified (no settings cmd exists) |
| CSP string | OK, exact match to spec. `devCsp` see M3 |
| Navigation lock | OK for current needs; opener deferral justified. `window.open` is denied by wry 0.57 default (`webview2/mod.rs` `SetHandled(true)` when no handler) — no gap |
| DLL hardening first line of main + `/DEPENDENTLOADFLAG:0x800` | OK. Fail-closed `expect` acceptable |
| `ffi_guard!` + parking_lot | OK |
| `SensitiveText` | OK. `SecretString` deferral: fine (YAGNI) |
| Logging 5x1MB INFO | OK functionally; see M1/M2. Custom writer justified (tracing-appender has no size rotation) |
| Release profile | OK, exact |
| single-instance first plugin | OK |
| CI steps list | All present. See M4, L-CI |
| LICENSE, deny.toml license policy | OK (allowlist implicitly rejects GPL family; MPL-2.0 justification fine) |
| Releases repo | Not created — awaiting user (as stated) |
| Success: CI green | Unproven until first push |
| Success: nav external blocked (test) | Unit test on pure `is_app_origin` only; plugin registration itself untested (L6) |

Manifest deviation: `windows-app-manifest.xml` is byte-equivalent to tauri-build's default manifest -> no loss of behaviour vs stock Tauri. Static VC runtime still applied by tauri-build (`static_vc_runtime` path unaffected). Fine.

## Critical
None.

## High
None.

## Medium

**M1. Log rotation failure permanently silences logging** — `crates/askanywhere-core/src/logging.rs:87-104,110-111`
- Scenario: any process holds `askanywhere.log` or `askanywhere.4.log` open without `FILE_SHARE_DELETE` (log viewer, backup/AV scanner). Once file > 1 MB, `rotate()` -> `fs::rename` fails -> `write` returns `Err` *before* writing. `written` stays > max, so every subsequent event retries flush+remove+rename (syscalls per log line) and is dropped. tracing-subscriber swallows write errors -> logs silently stop for the rest of the session. Partial failure mid-loop also leaves files shuffled.
- Fix: on rotate error, keep appending to current file and back off (e.g. reset `written = 0` or retry only after another `max_bytes`); never drop the line. Add a test with a locked `.N.log`.

**M2. Log init failure aborts app start silently** — `src-tauri/src/lib.rs:31` + `logging.rs:23-39`
- Scenario: `app_log_dir` not creatable / `askanywhere.log` opened exclusively by another tool -> `setup` returns Err -> `.run(..).expect(..)` panics -> exit 101. Release has no console and the redacting panic hook was never installed -> user sees nothing; app never starts. A background utility should not die because logs are unavailable.
- Fix: in `setup`, on `logging::init` error fall back to a no-file subscriber (or stderr) and still install the panic hook; i.e. split `install_redacting_panic_hook()` out and call it unconditionally first thing in `run()`.

**M3. `devCsp` is never applied on Windows desktop; CSP never exercised before release** — `src-tauri/tauri.conf.json:40-49`, `docs/system-architecture.md:37-38`
- Evidence: tauri 2.12.4 injects CSP only in `get_asset` (custom protocol, `manager/mod.rs:~427`); dev server is proxied only on mobile (`protocol/tauri.rs` `#[cfg(all(dev, mobile))]`). Desktop `pnpm tauri dev` loads `http://localhost:1420` directly -> no CSP at all. Popup is hidden in release, so nobody sees CSP violations there either.
- Impact: CSP breakage (e.g. Vite inlining small assets as `data:` URIs — default `assetsInlineLimit` 4096 vs `img-src 'self'`/`font-src` fallback; inline styles from a future dep) surfaces only in shipped builds. Doc claims devCsp "relaxes ... for pnpm tauri dev" — inaccurate.
- Fix: either emit the dev CSP from Vite (`server.headers['Content-Security-Policy']`) and drop `devCsp`, or keep it and fix the doc. Set `build.assetsInlineLimit: 0` in `ui/vite.config.ts`. Add a release smoke check that renders the popup once (phase 2 at latest).

**M4. Core-isolation CI guard fails open** — `.github/workflows/ci.yml:59-66`
- Verified: with `bash -eo pipefail` (GitHub `shell: bash`), `if cargo tree ... | grep ...; then` — if `cargo tree` errors (package renamed, `--locked` mismatch), pipeline is non-zero -> `if` false -> step passes. Reproduced with `-p askanywhere-core-typo`: "STEP PASSED (exit 0)".
- Fix:
  ```bash
  tree=$(cargo tree -p askanywhere-core -e normal --prefix none --locked)
  if grep -E '^(windows|windows-sys|tauri[a-z-]*) v' <<<"$tree"; then ...; exit 1; fi
  ```
- Forward risk (same step): once core takes `tokio`/`reqwest` (providers live in core per plan) `windows-sys` arrives transitively (mio/socket2) -> false positive -> pressure to weaken guard. Decide now: invariant = core's *direct* deps exclude `windows*`/`tauri*` (`--depth 1`), plus transitive check for `tauri*` and `windows` (not `-sys`) only.

## Low

**L1. Navigation guard: dev-origin gate uses `debug_assertions`, Tauri uses `is_dev()`** — `src-tauri/src/navigation_guard.rs:28-34`. `pnpm tauri build --debug` trusts `localhost:1420` though assets are bundled. Use `cfg!(debug_assertions) && tauri::is_dev()`.

**L2. Guard allows both `http` and `https://tauri.localhost` + `tauri://localhost` on Windows** — `navigation_guard.rs:42-45`. App uses `http://tauri.localhost` (`useHttpsScheme` default false); `https://tauri.localhost` is not intercepted by wry, goes to loopback:443, and Tauri's `is_local_url` (`webview/mod.rs:1961`) would treat it as local (IPC-capable). Practically blocked by TLS cert validation, so defense-in-depth only. Tighten to the scheme Tauri actually serves (`cfg(windows)` -> `http` only unless `useHttpsScheme`); drop `tauri://` on Windows; update test at line 62.
Lookalike hosts, ports, userinfo, trailing dot, opaque schemes, dev exact-origin: all correct (`Url::origin` tuple compare; opaque never equal).

**L3. Single-instance callback runs inside a third-party `extern "system"` wndproc without guard** — `src-tauri/src/lib.rs:22-27`; plugin calls it from `single_instance_window_proc` (`platform_impl/windows.rs:167+`). Panic there = abort (Rust >=1.81). Trivial today; phase 2 will likely show/focus popup here. Wrap body in `ffi_guard!((), {...})` now and extend code-standards rule to "closures invoked from third-party Win32 callbacks". argv/cwd ignored + not logged: good (WM_COPYDATA is sendable by any same-desktop process).

**L4. `/WX` has no rationale comment** — `src-tauri/build.rs:21`. Likely intent (good): turn LNK4044 "unrecognized option" into an error so hardening flags can't be silently ignored. Applies to all link targets; future dep with LNK4099/LNK4098 warnings will break builds. Add a comment stating why. Path-with-space for `/MANIFESTINPUT`: fine (cargo passes link-arg as one argv; verified builds in this path).

**L5. Panic hook replaces default in debug too** — `logging.rs:41-48`. Devs lose panic messages on stderr in `tauri dev`. Optionally chain previous hook under `cfg(debug_assertions)`. Payload never logged: confirmed. `ffi_guard!` hygiene: `$crate::__tracing`, fully qualified std paths, `file!/line!` resolve to call site, default evaluated lazily — correct. Note: `return` in body returns from closure (same type, fine); `?` not usable unless body returns Result — document in macro doc.

**L6. Nav-lock test covers pure fn only** — `navigation_guard.rs:49-96`. Regression where `configure()` drops `.plugin(navigation_guard::init())` would pass CI. Add assertion in `lib.rs` tests that plugin is registered (e.g. via `app.plugin(...)`/name check) if mock runtime lacks navigation.

**L7. `.gitignore` gaps** — `.gitignore`:
- `*.p12` missing (signing certs, phase 8). Verified `cert.p12` -> TRACKED.
- `!.env.example` re-includes `.claude/.env.example` (ClaudeKit template, 120 lines, values empty — no secret, but contradicts "only repo rules tracked"). Use `!/.env.example`.
- Stray empty file `n` at repo root (20:55, likely redirect typo) — delete before first commit.
- `plans/**/*` ignored while `docs/development-roadmap.md:3`, `system-architecture.md:62` link into `plans/` -> dangling for other clones. Confirm intent.

**L8. CI hygiene** — `ci.yml`:
- `:34` `rustup show active-toolchain || rustup toolchain install` — `show` succeeds without installing on rustup >=1.28, so install relies on proxy auto-install. Use plain `rustup toolchain install` (idempotent, reads rust-toolchain.toml).
- No `timeout-minutes` (default 360).
- `:69` `pnpm tauri build` lacks `--locked` (earlier steps lock anyway; minor).
- cargo-deny job: repo `rust-toolchain.toml` will make the action container install 1.94.1 + msvc std; works if image uses rustup — confirm on first run. Advisory DB updates can fail PRs unrelated to changes; consider advisories on schedule, licenses/bans/sources on PR.
- Action SHAs: all 5 verified = tagged commits (checkout v7.0.1, action-setup v6.1.0, setup-node v7.1.0, rust-cache v2.9.2, cargo-deny-action v2.1.1). pnpm setup before setup-node for `cache: pnpm`: correct. `[graph] targets = windows-msvc` makes ubuntu deny run evaluate Windows graph: correct. Installer glob fails loud if no file: good.

**L9. `askanywhere-platform` depends on core but uses nothing** — `crates/askanywhere-platform/Cargo.toml:11`. YAGNI; remove until needed.

**L10. UI** — `ui/src/popup/popup-keys.ts:5-7`: Esc during IME composition (Vietnamese/Japanese IME) would dismiss popup; guard with `event.isComposing`. `void popupDismiss()` -> unhandled rejection on IPC error; add `.catch`. Consider `app.security.freezePrototype: true` before LLM output lands (phase 3).

**L11. Docs overclaims**
- `README.md:61-62` "Installers ... are published to public askanywhere-releases" — repo does not exist; say "will be".
- `docs/code-standards.md:43-44` "no releases younger than 1 day (pnpm minimumReleaseAge)" — not set in repo (`pnpm config get minimumReleaseAge` -> undefined; relies on pnpm 11 default); nothing enforces it for crates. Set `minimumReleaseAge: 1440` in `pnpm-workspace.yaml`; reword crates part as manual policy.
- `docs/code-standards.md:9-10` "CI fails if cargo tree shows them" — true only after M4 fix.
- `docs/system-architecture.md:37-38` devCsp — see M3.
- `LICENSE:16-17` notices "listed in About screen" — not implemented (draft; ok if tracked to phase 7).
- Phase file frontmatter `status: pending` vs roadmap "Implemented" — lead to update.

## Security invariants (c)
- Redaction: `SensitiveText` Debug/Display/`{:#?}`/nested tested; no Deref/AsRef/serde — good. Nav-guard logs scheme only; single-instance doesn't log argv — good. Tauri internals use `log` crate, not bridged into tracing (no `tracing-log` feature) -> no third-party content in file. Good.
- IPC: `withGlobalTauri:false`, capability `local:true`, `windows:["popup"]`, only `allow-popup-dismiss`; core perms (`core:default`) not granted -> popup can't even call window APIs. Good.
- `.gitignore`: secrets patterns OK except `*.p12`; see L7.

## Idioms / size (d)
All files < 200 LOC (max `logging.rs` 166). Rust snake_case, TS kebab-case. `#[tauri::command]` returning `Result<(), String>` acceptable for now. Workspace lints wired in all crates. Fine.

## Recommended actions (priority)
1. M4 guard fail-open fix + decide direct-vs-transitive invariant.
2. M2 make log init non-fatal; install panic hook unconditionally first.
3. M1 rotation failure fallback + test.
4. M3 fix dev CSP (Vite header) or doc; `assetsInlineLimit: 0`.
5. L7 delete `n`, add `*.p12`, anchor `!/.env.example`.
6. L1/L2/L3/L4 small hardening + comments; L11 doc wording.

## Plan follow-ups
Steps 1-10 implemented except releases repo (user). Step 11 n/a. Success criteria: all locally met except "CI green" (unrun). Recommend marking phase 1 done after M1-M4 + first green CI.

## Unresolved questions
1. Should `plans/` be committed (docs link to it)?
2. Core isolation invariant: direct deps only, or full transitive tree? (Affects phase 3/4 when tokio/reqwest join core.)
3. Is `/WX` intended as hardening-flag guard (LNK4044) or something else?
4. cargo-deny-action container + `rust-toolchain.toml` behaviour unverified until first CI run.
5. Release-build UI render (CSP under `http://tauri.localhost`) not observed since popup is hidden — acceptable to defer to phase 2?

## Disposition (main session, 2026-10-21)

- M1 fixed: failed rotation → keep appending, retry after 60 s; Windows test holds `t.1.log` without delete-share.
- M2 fixed: panic hook installed first in `run()`; `logging::init(Option<&Path>)` never blocks startup (file layer optional, warn logged).
- M3 fixed: Vite sends `devCsp` (read from tauri.conf.json) as header; `assetsInlineLimit: 0`; arch doc corrected. Verified via WebView2 CDP: release + dev render, scoped CSS applied, 0 CSP violations (dev only 404 favicon.ico).
- M4 fixed: output captured before grep; rule = direct deps only (`--depth 1`); verified typo → exit 101, positive control on platform crate detects `windows`.
- L1, L2, L3, L4, L5, L7 (`*.p12`, `!/.env.example`), L8 (rustup step, timeouts, `tauri build -- --locked`), L10 (isComposing, rejection caught, `freezePrototype`), L11 docs: fixed.
- Declined: L6 (plugin-wiring integration test — mock runtime has no navigation path; revisit when popup shows LLM output, phase 3); L9 (platform→core dep kept: phase 2 types use `SensitiveText` immediately).
- Open: `n` file + `plans/` tracking → user; cargo-deny container vs rust-toolchain.toml → first CI run.
