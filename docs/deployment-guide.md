# Deployment guide — releases, signing, updater keys

Releases are built by `.github/workflows/release.yml` from a `v*` tag on the private source
repo and published to the public **`lettaidev/askanywhere-releases`** repo. Installed apps
check `https://github.com/lettaidev/askanywhere-releases/releases/latest/download/latest.json`
(30 s after start, then daily; Settings → About can turn it off or check now).

## One-time setup

1. **Releases repo** — create public `lettaidev/askanywhere-releases` with one commit (a
   README), so `gh release create` can tag it.
2. **Fine-grained token** — owner: lettaidev; repository access: only
   `askanywhere-releases`; permission: Contents read/write. Save as secret `RELEASES_TOKEN`.
3. **Protected environment** — source repo → Settings → Environments → `release`: required
   reviewer = owner; deployment branches/tags: `v*` tags only. All release secrets live
   here, never as repo-wide secrets. Protect `v*` tags (rulesets) so only the owner can push.
4. **Updater key (production)** — on an offline/trusted machine:
   ```powershell
   pnpm tauri signer generate -w $HOME\.tauri\askanywhere-production.key   # set a strong password
   ```
   - Back the private key + password up in **two** separate places (e.g. password manager
     and an encrypted offline drive). Losing it means installed apps can never auto-update
     again (users would have to reinstall by hand).
   - Put the public key (`.key.pub` contents) in `src-tauri/tauri.conf.json` →
     `plugins.updater.pubkey`, replacing the **staging** key, and commit.
   - Environment secrets: `TAURI_SIGNING_PRIVATE_KEY` (file contents),
     `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
5. **Authenticode** — choose the vendor (OV with cloud HSM, Azure Artifact Signing if
   eligible, or EV), then implement its branch in `tools/sign-windows-file.ps1` (always with an
   RFC 3161 timestamp), add its credentials as environment secrets and set the environment
   variable `ASKANYWHERE_SIGNING_PROVIDER`. Until then the signing step fails and nothing is
   published.

### Staging key

Development builds embed the staging public key; its private key is
`%USERPROFILE%\.tauri\askanywhere-staging.key` (no password, never committed). Use it only for
update dry runs: install a release build of vX (debug builds never check on their own), build
vX+1 with `TAURI_SIGNING_PRIVATE_KEY` = the staging key and
`--config '{"bundle":{"createUpdaterArtifacts":true}}'`, write its manifest with
`node tools/write-latest-json.mjs <version> <setup.exe> latest.json "" lettaidev/askanywhere-releases --allow-staging`,
publish both as a test release, then About → Check now on vX. Delete the test release
afterwards. `write-latest-json.mjs` refuses the staging key without `--allow-staging`, so the
release workflow can never publish it.

## Cutting a release

1. Bump `version` in the root `Cargo.toml` (`[workspace.package]`), run the checks, commit.
2. `git tag vX.Y.Z && git push origin vX.Y.Z`.
3. Job **verify** (no secrets): tag = version, UI + Rust checks, unsigned build.
4. Approve job **publish** in the `release` environment: third-party notices regenerated and
   `tauri build --no-bundle` run **without** secrets (build scripts, proc-macros and the UI
   build never see the keys); then `tauri bundle` with the keys (exe + installer
   Authenticode-signed, `*-setup.exe.sig` updater signature), signature/timestamp + < 15 MB
   checks, `latest.json` (fails if the `.sig` key is not the key the app embeds, or is the
   staging key), and a **draft** release on the releases repo.
5. Submit the signed installer to Microsoft Defender
   (https://www.microsoft.com/wdsi/filesubmission) as software developer, then **publish the
   draft**: only then do installed apps see the update.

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
