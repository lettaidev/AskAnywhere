---
title: Automatic unsigned Windows releases
date: 2026-12-15
summary: "Release workflow publishes live from a v* tag without Authenticode; public releases repo created"
---

# Automatic unsigned Windows releases

## What happened
The in-app updater (`src-tauri/src/app_updater.rs`) and the tag-driven release workflow already existed but had never run: Authenticode signing failed closed with no vendor, the public releases repo did not exist, releases were drafts behind a manual approval, and the app still embeds the staging updater key.

## Changes
- `.github/workflows/release.yml`: Authenticode is optional. With `ASKANYWHERE_SIGNING_PROVIDER` unset the bundle has no `signCommand`, the run logs a warning and the Authenticode check is skipped. A set provider still requires valid signed and timestamped files. The release is published live with `--latest` instead of `--draft`.
- `tools/sign-windows-file.ps1`: the header now says it is only called when a provider is set.
- Created the public repo `lettaidev/askanywhere-releases` with a README commit.
- Docs updated: README (status and install, EN and VI), deployment guide, system architecture, PDR, roadmap.

## Decision
The user chose unsigned releases for now, a separate public releases repo (source stays private) and fully automatic publishing on tag push.

## Next steps
- Generate the production updater key, swap its public key into `tauri.conf.json` and set `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. `write-latest-json.mjs` refuses the staging key, so releases fail until this is done.
- Create a fine-grained token for the releases repo and set it as `RELEASES_TOKEN`.
- Protect `v*` tags.
- Changes are not committed.

> Historical work record — not durable authority. Prefer docs/specs/ADRs for current decisions.
