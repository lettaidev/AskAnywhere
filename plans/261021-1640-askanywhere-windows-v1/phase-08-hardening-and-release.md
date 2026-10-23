---
phase: 8
title: "Hardening and release"
status: in-progress
priority: P1
effort: "9d"
dependencies: [1, 2, 3, 4, 5, 6, 7]
---

# Phase 8: Hardening and release

## Overview
Close every §8 edge case plus lifecycle cases, deferred spike items (Win10, full DPI matrix), crash/dump privacy, extended canary, §7 perf validation, hardened release pipeline, signed per-user installer with full uninstall cleanup, user docs.

## Requirements
- Functional: all edge/lifecycle situations handled with gentle notices; release artifacts Authenticode-signed + updater-signed; uninstall removes data and keys.
- Moved from phase 7 (2026-10-23, user):
  - **Auto-updater**: `tauri-plugin-updater`, check at start + every 24 h (toggle); "Install & restart" from tray; waits until no capture/paste is running. Endpoint `https://github.com/<owner>/askanywhere-releases/releases/latest/download/latest.json`; production keypair generated offline (private key backed up in two places, rotation runbook in `docs/deployment-guide.md`); separate staging keypair; dry run vX → vX+1. Update check sends no user data. [RT-1][RT-14]
  - **Third-party license list** for About, generated in the release build (`cargo-about` + `license-checker`).
- Non-functional: §7 targets verified; installer <15 MB enforced in CI.

## Architecture
- **Crash boundary** [RT-9]: `ffi_guard!` on all callbacks (phase 1 rule — audit here); IPC handlers + session task supervised (force cleanup to Idle + clipboard restore path); panic hook logs location only and posts a message (no UI work in hook).
- **Crash-dump privacy** [RT-15]: `WerAddExcludedApplication` for our exe; WebView2 crash reporting disabled via browser args if spike confirms it works; canary test extended to settings dir, `.bak`/corrupt copies, exports, WebView2 user-data dir, log dir, crash-dump dirs.
- **Installer** [RT-14]: NSIS per-user at Tauri default `$LOCALAPPDATA\${PRODUCTNAME}` (no admin); WebView2 **`embedBootstrapper`** (no unverified %TEMP% download); NSIS uninstall hook runs `askanywhere.exe --uninstall-cleanup` (deletes app data/local data dirs + keyring entries) when "delete app data" checked.
- **Release CI** [RT-14]: tag `v*` (private source repo) → job A (no secrets): `pnpm install --frozen-lockfile --ignore-scripts`, `cargo build --locked`, `tauri build` unsigned artifacts → job B in protected GitHub Environment (required reviewer = owner): Authenticode sign exe + installer (RFC3161 timestamp; vendor TBD) + `tauri signer sign` → publish Release + `latest.json` to public `askanywhere-releases` repo using a fine-grained token scoped to that repo only. Actions pinned by SHA; release tags protected. <!-- Updated: Validation Session 1 - releases repo, signing vendor TBD -->
- **OS floor**: Windows 10 1809 (build 17763) + Windows 11; installer blocks older builds. On machines without WebView2 runtime (common on 1809), `embedBootstrapper` needs internet during install — documented; offline standalone runtime out of scope (breaks 15 MB). <!-- Updated: Validation Session 1 - min Windows 10 1809 -->

## Edge-case & lifecycle matrix (rows in `docs/app-compatibility-matrix.md` or manual script)
| Situation | Expected |
|---|---|
| Nothing selected | ask-anything; Insert at caret / Copy |
| Text over limit | warn + truncate |
| Clipboard image / files / HTML | restored byte-identical (whitelist); unsafe → clipboard capture skipped + notice |
| Unreadable app (RDP client, games, canvas) | notice; ask-anything usable |
| Password field | refused, notice |
| Target elevated | notice, no injection |
| User switches app mid-stream | session kept; Replace returns to verified target; if user re-entered target → Copy + notice |
| Target closed / HWND reused | identity mismatch → result kept in popup, clipboard untouched |
| Network drop | partial kept, Retry |
| Hotkey during capture/paste | ignored |
| Multia-monitor mixed DPI 100/125/150/200% | popup on caret's monitor, fully visible |
| Sleep/resume, lock screen, RDP into machine, fast user switch | hotkeys still work after resume; no capture on secure desktop; no crash |a
| WebView2 process crash | popup recreated; capture refused until UI alive |
| Win10 1809 + Win10 22H2 pass | phase 2b matrix re-run on both (1809: no WebView2 preinstalled, older UIA/clipboard-history behavior) |

## Related Code Files
- Create: `src-tauri/src/{panic_boundary.rs,uninstall_cleanup.rs}`, `src-tauri/windows/nsis-hooks.nsh`
- Create: `crates/askanywhere-core/tests/log_privacy_canary_test.rs`
- Create: `.github/workflows/release.yml`, `tools/perf-report.ps1`
- Create: `docs/{deployment-guide.md,privacy-statement.md}`
- Modify: `README.md` (user guide sections vi + en), `docs/{system-architecture.md,app-compatibility-matrix.md,development-roadmap.md}`, `.github/workflows/ci.yml` (size gate, canary), `src-tauri/tauri.conf.json` (installer)

## Implementation Steps
1. Callback/IPC guard audit + fault-injection test: forced panic in platform call → process alive, session Idle, clipboard restored.
2. Walk edge/lifecycle matrix incl. Win10 + DPI; fix gaps.
3. WER exclusion + WebView2 crash reporter check; extended canary in CI.
4. Perf on low-end Win10 1809 VM (2 vCPU, 4 GB) + Win10 22H2 + Win11: hotkey p95, startup, idle CPU 10 min, RAM after 1 h; `reports/perf-validation-report.md`.
5. Installer config (embedBootstrapper, uninstall hook) + size gate; uninstall test row (data dirs + Credential Manager entries gone).
6. Release pipeline split + protected environment + releases-repo publishing; **gate: signing vendor chosen and cert issued** (else stop before public link); signed build → Microsoft Defender false-positive submission before public link.
7. Docs: README user guide (vi/en), privacy statement (what is sent where), deployment guide (signing, updater key backup/rotation).
8. Final acceptance run of plan.md criteria on clean VM.

## Decisions (2026-10-23, user)
- Updater key: a **staging** keypair now (private key outside the repo, `%USERPROFILE%\.tauri\askanywhere-staging.key`); the production key is generated offline by the owner and its public key replaces the staging one before the first public release.
- Authenticode: vendor still open → the release workflow gets a **gated signing step** (`tools/sign-windows-file.ps1`) that fails closed until a vendor's secrets are configured; nothing unsigned is published.
- WebView2 crash dumps (2026-10-23, user): accepted, not a release blocker. They stay in the app's own `EBWebView\Crashpad` folder (removed by uninstall with "delete app data"); uploads follow Windows diagnostic-data settings, as the privacy statement discloses. No undocumented browser flags.
- Releases repo: `lettaidev/askanywhere-releases`; endpoint `https://github.com/lettaidev/askanywhere-releases/releases/latest/download/latest.json`.

## Findings from scout (2026-10-23)
- Already in place: `ffi_guard!` on callbacks, redacting panic hook, popup WebView2 crash recovery, DLL search-order hardening, `catch_unwind` around capture/paste/answer tasks.
- Tauri's NSIS uninstaller already deletes `$APPDATA\com.askanywhere.app`, `$LOCALAPPDATA\com.askanywhere.app` (logs, history, WebView2 data) when "delete app data" is ticked, and the HKCU `Run` value; hooks also run in update mode, so ours checks `$UpdateMode`. Missing: Credential Manager keys (`AskAnywhere/api-key/…`).
- `bundle.createUpdaterArtifacts` needs the private key at build time → enabled only in the release workflow (`--config`), so local/CI builds stay key-free.

## Slices (this round: code + scripts + docs; user gates listed after)
- **A updater** — `tauri-plugin-updater` (Rust only, no JS grant); `update_check` setting (default on); check 30 s after start then every 24 h; About: status + "Check now" + "Install & restart"; tray "Install update … and restart" when one is found; install pauses hotkeys, closes the session and waits for capture/paste (shared with Quit) before the installer takes over.
- **B uninstall + installer** — `askanywhere.exe --uninstall-cleanup` deletes every `AskAnywhere/api-key/*` credential; `src-tauri/windows/nsis-hooks.nsh`: pre-install blocks Windows builds < 17763; pre-uninstall runs the cleanup when "delete app data" is ticked and not updating; `embedBootstrapper`; per-user install.
- **C crash privacy** — `WerAddExcludedApplication` for our exe at start; WebView2 crash reporter disabled through browser arguments shared by every window (same args everywhere, Tauri's defaults kept).
- **D canary** — `crates/askanywhere-core/tests/log_privacy_canary_test.rs`: canary text/key through logging, provider errors (local mock server), settings save/corrupt `.bak`/export → scan the temp root (UTF-8, UTF-16LE, base64); `tools/privacy-canary-scan.ps1` scans the real app dirs + WER/CrashDumps after a manual run.
- **E licenses** — `tools/third-party-notices.mjs` (cargo-about JSON + `pnpm licenses list`) → `ui/src/generated/third-party-notices.json` (committed, regenerated by the release workflow); About lists them.
- **F CI/release** — CI installer size gate (< 15 MB); `.github/workflows/release.yml`: job A (no secrets) checks + unsigned build; job B (environment `release`, owner approval) signed build (`signCommand` + updater key) → `latest.json` → publish to the releases repo with a fine-grained token; actions pinned by SHA.
- **G docs** — README user guide (vi + en), `docs/privacy-statement.md`, `docs/deployment-guide.md` (signing, updater key backup/rotation, release steps), architecture/roadmap.
- **User gates (not code)**: signing vendor + cert, create releases repo + token, production updater key, Win10 1809/22H2 + low-end VM perf run, edge/lifecycle matrix walk, Defender submission, final acceptance on a clean VM.

Status 2026-10-23: slices A–G built; review 3 High + 4 Medium + 9 Low fixed/documented, 1 Low
accepted ([test report](./reports/phase-08-hardening-release-test-report.md)); manual round and
user gates pending.

## Success Criteria
- [ ] All matrix rows pass.
- [ ] §7 targets met (or deviations accepted by user).
- [ ] Extended canary green.
- [ ] Signed installer <15 MB installs without admin; SmartScreen shows publisher; uninstall leaves no data/keys.
- [ ] plan.md acceptance criteria all checked.

## Risk Assessment
- New OV cert lacks SmartScreen reputation → EV/cloud signing or reputation via beta.
- AV heuristics (SendInput + clipboard + hotkey) → Defender submission, no packers/obfuscation.
- Low-end VM misses 200 ms → keep popup warm, defer non-critical init, re-measure.
