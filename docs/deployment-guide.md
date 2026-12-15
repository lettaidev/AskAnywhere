# Deployment guide — releases, signing, updater keys

Releases are built by `.github/workflows/release.yml` from a `v*` tag and published on this
public repo's own Releases page (**`lettaidev/AskAnywhere`**), where users download the
installer. Installed apps check
`https://github.com/lettaidev/AskAnywhere/releases/latest/download/latest.json`
(30 s after start, then daily; Settings → About can turn it off or check now).

## One-time setup

1. **Release token** — none to create: the publish job uses the workflow's own
   `GITHUB_TOKEN` with `contents: write`, granted to that job only.
2. **Public repo safety** — Settings → Actions → General: keep "Require approval for all
   outside collaborators" for fork pull request workflows. Fork PRs never see secrets, and
   only a `v*` tag push runs the release workflow.
3. **Environment** — source repo → Settings → Environments → `release` (the first release
   run also creates it): deployment branches/tags: `v*` tags only. No required reviewer, so a
   tag publishes without a manual step; add the owner as reviewer to gate releases by hand.
   Prefer environment secrets over repo-wide ones. `v*` tags are protected by the tag ruleset
   "Protect release tags": only the admin role (the owner) can create, update or delete them,
   since pushing a tag is what publishes to every installed app.
4. **Updater key (production)** — on an offline/trusted machine:
   ```powershell
   pnpm tauri signer generate -w $HOME\.tauri\askanywhere-production.key   # set a strong password
   ```
   - Back the private key + password up in **two** separate places (e.g. password manager
     and an encrypted offline drive). Losing it means installed apps can never auto-update
     again (users would have to reinstall by hand).
   - Put the public key (`.key.pub` contents) in `src-tauri/tauri.conf.json` →
     `plugins.updater.pubkey` and commit. Done 2026-12-15: key id `22475E77C8103F8D`.
   - Secrets `TAURI_SIGNING_PRIVATE_KEY` (file contents) and
     `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. They are currently repository secrets; moving them
     to the `release` environment limits them to the publish job.
5. **Authenticode (optional for now)** — while the environment variable
   `ASKANYWHERE_SIGNING_PROVIDER` is unset, the exe and installer ship without Authenticode:
   the run logs a warning, SmartScreen shows "Windows protected your PC" on first install
   (users click More info → Run anyway), and updates are still verified with the updater key.
   To sign, choose the vendor (OV with cloud HSM, Azure Artifact Signing if eligible, or EV),
   implement its branch in `tools/sign-windows-file.ps1` (always with an RFC 3161 timestamp),
   add its credentials as environment secrets and set `ASKANYWHERE_SIGNING_PROVIDER` to the
   branch name. From then on a release fails unless both files are validly signed and
   timestamped.

### Staging key

The app embeds the production public key. The staging key exists only for update dry runs;
its private key is `%USERPROFILE%\.tauri\askanywhere-staging.key` (no password, never
committed). For a dry run, temporarily (never committed) set `src-tauri/tauri.conf.json` →
`plugins.updater.pubkey` to the contents of `askanywhere-staging.key.pub` and
`plugins.updater.endpoints` to a separate test repo (installed apps read this repo's latest
release, so never test here). Then install a release build of vX (debug builds never check
on their own), build vX+1 with `TAURI_SIGNING_PRIVATE_KEY` = the staging key and
`--config '{"bundle":{"createUpdaterArtifacts":true}}'`, write its manifest with
`node tools/write-latest-json.mjs <version> <setup.exe> latest.json "" <owner>/<test-repo> --allow-staging`,
publish both as a test release on the test repo, then About → Check now on vX. Delete the
test release and revert `tauri.conf.json` afterwards. `write-latest-json.mjs` refuses the
staging key without `--allow-staging`, so the release workflow can never publish it.

## Cutting a release

1. Bump `version` in the root `Cargo.toml` (`[workspace.package]`), run the checks, commit.
2. `git tag vX.Y.Z && git push origin vX.Y.Z`.
3. Job **verify** (no secrets): tag = version, UI + Rust checks, unsigned build.
4. Job **publish** starts right after (no approval): third-party notices regenerated and
   `tauri build --no-bundle` run **without** secrets (build scripts, proc-macros and the UI
   build never see the keys); then `tauri bundle` with the keys (`*-setup.exe.sig` updater
   signature; exe + installer Authenticode-signed when a vendor is set), signature/timestamp
   (when signed) + < 15 MB checks, `latest.json` (fails if the `.sig` key is not the key the
   app embeds, or is the staging key), and a **live** release marked latest on the releases
   repo. Installed apps see it at their next check (30 s after start, then daily).
5. Optional: submit the installer to Microsoft Defender
   (https://www.microsoft.com/wdsi/filesubmission) as software developer if users report a
   false positive. A bad release cannot be recalled from apps that already installed it:
   fix forward with a higher version (deleting the release only stops new installs).

## Rotating the updater key

The app trusts exactly one public key, so rotation needs a bridge release:

1. Generate the new keypair (as above), back it up.
2. Release vN **signed with the old key** whose config carries the **new** public key.
3. Once most installs run vN, sign vN+1 with the new key. Installs older than vN must
   reinstall by hand.
4. If the old private key leaked there is no revocation: publish the bridge release vN at
   once and ask users to update; anything signed with the old key afterwards is untrusted.

## Installer behaviour

- NSIS, per-user (`%LOCALAPPDATA%\AskAnywhere`), no admin. Blocks Windows builds below
  17763 (Windows 10 1809).
- WebView2: embedded bootstrapper (installs the runtime if missing; needs internet).
- Every uninstall removes the startup entry. With "Delete the application data" it also
  removes `%APPDATA%\com.askanywhere.app`, `%LOCALAPPDATA%\com.askanywhere.app` (settings,
  history, logs, web view data) and — after asking to close a running app, via
  `askanywhere.exe --uninstall-cleanup` — every `AskAnywhere/api-key/*` credential and the
  Windows Error Reporting opt-out. Updates skip all of this. The Windows-version check runs
  when installing starts (after the installer pages): Tauri's template has no earlier hook.
