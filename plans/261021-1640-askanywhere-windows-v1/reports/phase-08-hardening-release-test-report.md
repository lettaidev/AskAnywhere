# Phase 8 — hardening and release test report

Date: 2026-10-23 · Build: working tree on `main` after `18482c7` (phase 8 round 1 uncommitted)

## Automated

| Gate | Result |
|---|---|
| `cargo fmt --all --check` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace` | PASS — core 122 + privacy canary 1, app shell 59, platform 15 |
| `cargo test -p askanywhere-platform -- --ignored credential` (real Credential Manager, self-cleaning) | PASS — round trip + delete-all-by-prefix (other names kept) |
| `cargo deny check` | PASS — advisories, bans, licenses, sources (updater on native TLS: no rustls/ring/ISC) |
| `pnpm -C ui check` | PASS — 0 errors / 0 warnings |
| `pnpm -C ui test` | PASS — 32 tests |
| `pnpm -C ui build` | PASS — notices in a lazy chunk (378 kB, 36 kB gzip) |
| `node tools/third-party-notices.mjs` | PASS — 276 packages, 78 license texts (0BSD, Apache-2.0, MIT, BSD-3, MPL-2.0, Unicode-3.0, Zlib) |
| `pnpm tauri build` (unsigned NSIS, hooks + embedded bootstrapper) | PASS — `AskAnywhere_0.1.0_x64-setup.exe` 4.11 MiB (was 2.47; +bootstrapper), exe 10.3 MB |
| Release flow locally: `tauri build --no-bundle` then `tauri bundle --bundles nsis` | PASS — same 4.11 MiB installer |
| Clean `pnpm install --frozen-lockfile --ignore-scripts` → UI check/test/build | PASS |
| `tools/write-latest-json.mjs` with a staging-signed file | PASS — refuses the staging key (exit 1); `--allow-staging` writes it; key ids match (7AE0945DCFA3400C) |
| `tools/privacy-canary-scan.ps1` | PASS on control folders; finds UTF-8, UTF-16 and base64 copies (exit 1); locked app file → INCOMPLETE (exit 2) |

Review: 0 Critical; 3 High, 4 Medium, 9 Low fixed or documented, 1 Low accepted
([review + disposition](./from-code-reviewer-to-main-hardening-release-review-report.md)).

New tests:
- `log_privacy_canary_test`: canary selection, answer and key through the real rotating log
  writer, the redacting panic hook, `SensitiveText`/`SecretString` Debug+Display, provider
  answer + 400/500 echo of input and key + malformed stream (local server), settings saves,
  a damaged settings file holding user text, and export → no file under the temp root holds them (UTF-8, UTF-16LE, base64 ×3
  alignments); control: the scan finds planted UTF-16 and base64 copies.
- `credential_store` (ignored, real store): `delete_all(prefix)` removes only names with the
  prefix, second run 0.
- `settings_import_export`: a file never turns update checks off.
- ACL: `update_check` / `update_install` settings window only.

Not automatable here: updater against a real release (needs the releases repo), installer
OS-version block (needs a < 1809 machine), WER exclusion effect.

## Manual round (user) — PENDING

| # | Check | Result |
|---|---|---|
| 1 | Install the 4.11 MiB installer on a PC/VM **without** WebView2 → runtime installed by the bootstrapper; app starts | ☐ |
| 2 | Settings → About: version, "Check for updates automatically" on, "Check now" → "could not check" message while the releases repo does not exist (no crash; log line `update check failed`) | ☐ |
| 3 | Installed (release) build: auto check on → `update check` line in the log ~30 s after start; turn it off → restart → none after 1 min | ☐ |
| 4 | About → Show licenses → list opens, texts scroll | ☐ |
| 5 | Quit still waits for a running paste (phase 7 check 6 again) | ☐ |
| 6 | Uninstall **without** "Delete the application data" → keys still in Credential Manager (`cmdkey /list:AskAnywhere*`), data folders kept | ☐ |
| 7 | Reinstall, add a provider with a key, uninstall **with** "Delete the application data" → `%APPDATA%\com.askanywhere.app` and `%LOCALAPPDATA%\com.askanywhere.app` gone, no `AskAnywhere/api-key/*` in Credential Manager, no Run entry, `HKCU\Software\Microsoft\Windows\Windows Error Reporting\ExcludedApplications` has no `askanywhere.exe` | ☐ |
| 7b | App running, uninstall with "Delete the application data" → "close AskAnywhere?" prompt → Cancel → keys still in Credential Manager | ☐ |
| 8 | After a normal run: `HKCU\...\Windows Error Reporting\ExcludedApplications` lists `askanywhere.exe` | ☐ |
| 9 | Privacy canary, full app: fresh canary text selected + typed question + fake key (wrong key error) + history on/off + export → Quit → `tools/privacy-canary-scan.ps1 -Canary …` PASS | ☐ |
| 10 | Update dry run (after the releases repo exists; staging key, steps in `docs/deployment-guide.md`): install vX, publish vX+1 → tray shows "Install update" → download happens with hotkeys working, install while a paste runs waits → app restarts on vX+1, settings/keys/history kept; pull the network cable during the download → error after ≤ 120 s, hotkeys and tray fine | ☐ |

## Phase 8 success criteria (this round)

| Criterion | Status |
|---|---|
| Matrix rows (edge/lifecycle, Win10 1809/22H2, DPI) | Not started — needs VMs (user) |
| §7 targets | Not started — perf VM run (user) |
| Extended canary green | Automated PASS; full-app scan = manual check 9 |
| Signed installer < 15 MB, no admin, publisher shown, uninstall clean | Size + no admin + uninstall built (checks 1, 6, 7); signing blocked on vendor |
| plan.md acceptance criteria | Pending final run |

## Unresolved questions
- Signing vendor + certificate (blocks public release; `tools/sign-windows-file.ps1` fails until set).
- Releases repo + `RELEASES_TOKEN` + production updater key: owner action (see `docs/deployment-guide.md`).
