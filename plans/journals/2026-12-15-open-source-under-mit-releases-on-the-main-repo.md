---
title: "Open source under MIT, releases on the main repo"
date: 2026-12-15
summary: Main repo made public under MIT; release workflow and updater now use its own Releases page
---

# Open source under MIT, releases on the main repo

## What happened
The user reversed the separate-releases-repo design: the project goes open source, and releases live on the main repo, `lettaidev/AskAnywhere`.

## Changes (commit 288d3f9, pushed to main)
- LICENSE is now MIT (it was a proprietary draft). The workspace `license` is `MIT`, and the `deny.toml` comments are updated. `cargo deny check licenses` passes.
- The updater endpoint is now `https://github.com/lettaidev/AskAnywhere/releases/latest/download/latest.json`.
- `release.yml`: the publish job has `permissions: contents: write` and creates the release with `github.token` on `$GITHUB_REPOSITORY`. `RELEASES_TOKEN` is gone, and `write-latest-json.mjs` defaults to the main repo.
- Docs updated: README (release links, License section), deployment guide (no token step, fork PR safety, update dry runs must use a separate test repo), privacy statement, architecture, PDR, roadmap.
- The repo was made public after a history scan found no keys, tokens or private keys. All 40 commits, including the author email and the old plans/.claude files, are now public, as the user accepted.

## Not done
- Deleting `lettaidev/askanywhere-releases` needs the `delete_repo` gh scope, which the token lacks; the user has to run it.
- The production updater key and its secrets are still missing, so the first release fails at the `write-latest-json` staging-key guard.
- The user's own working-tree deletions of plans/ and .claude/, and their .gitignore edit, are left uncommitted.

> Historical work record — not durable authority. Prefer docs/specs/ADRs for current decisions.
