# UI / tools / CI production-readiness review (2026-10-27)

Scope: `ui/src/**`, `ui/*.html`, `ui/vite.config.ts`, `tools/*.mjs|*.ps1`, `.github/workflows/{ci,release}.yml`.
Read-only static review, cross-checked against `src-tauri/src/ipc/*.rs`, `provider_admin.rs`, `popup_window.rs`,
`paste_flow.rs`, `lib.rs` (open_link), `tauri.conf.json`. No builds/tests run (main session owns them).
i18n parity checked with a node script (394/394 keys, placeholders match, no empty strings).

## Verdict
UI is in good shape: no XSS path found, IPC types match Rust, i18n complete. Main risk is the **release
workflow**: its verify gates can pass when checks fail, and the "no secrets during build" split is weaker
than the comments claim.

## High

**H1. Release `verify` gates fail open: only the last command's exit code counts.** CONFIRMED
`.github/workflows/release.yml:59-68`. On Windows, `run:` defaults to `pwsh -command ". '{0}'"`. GitHub
prepends `$ErrorActionPreference='stop'` (this does not stop on a native exit code; `$PSNativeCommandUseErrorActionPreference`
defaults to false) and appends `exit $LASTEXITCODE` (GitHub docs, "Exit codes and error action preference").
- "UI checks": if `pnpm -C ui check` fails (svelte-check/TS errors) but `pnpm -C ui test` passes, the step is green.
- "Rust checks": failures in `cargo fmt --check` and `cargo clippy -D warnings` are hidden whenever `cargo test` passes.
The tag can then be published without those gates. `ci.yml` is not affected (one command per step), but the
tagged SHA does not have to have passed CI.
Fix: one command per step (as in ci.yml), or add `if ($LASTEXITCODE) { exit $LASTEXITCODE }` after each
command. The same pattern sits in "Third-party notices" (`release.yml:97-99`, safe today only because the node
script fails when cargo-about is missing).

## Medium

**M1. Secrets step runs on a runner that untrusted build code already touched.** PLAUSIBLE (needs a compromised dep)
`release.yml:96-128`. In the same `publish` job, before `TAURI_SIGNING_PRIVATE_KEY` comes in, the job runs
`cargo install cargo-about` (compiles crates.io code), every crate's `build.rs`/proc-macro, and the UI build.
All of them can write to the workspace and user profile. A malicious build script could:
(a) replace `node_modules/@tauri-apps/cli*` (which then runs `pnpm tauri bundle` with the key in env),
(b) change `tools/sign-windows-file.ps1`, or
(c) drop a PowerShell profile (the built-in `pwsh -command` shell does not pass `-NoProfile`).
So "Every build script ... run here, without any secret" stops direct reads but does not isolate.
Fix: build in a job without the environment and upload `target/release` + the frontend as artifacts. Bundle and
sign in a separate `environment: release` job that only runs `pnpm install --frozen-lockfile --ignore-scripts`
(no cargo build), using `shell: pwsh -NoProfile -File {0}`.

**M2. History "Clear all" failure message is wiped at once.** CONFIRMED
`ui/src/history/history-app.svelte:35-43` with `:21-24`. `clearAll()` sets `error = refusalText(e)`, then
`await load()`, and a successful `load()` runs `error = ""`. If `history_clear` fails (`historyNotSaved`,
file locked), the user never sees the error. The privacy action fails silently; the items stay, but nothing says
why. Fix: return early on failure, or only clear `error` in `load()` when it set the error itself.

## Low

**L1. Link open failures are silent; the confirm card outlives its answer.** CONFIRMED
`ui/src/popup/response-view.svelte:51-56`. If `open_link` is refused (`invalidLink`, e.g. an `http://` URL that
Url::parse rejects) or fails (`browserFailed`, `src-tauri/src/lib.rs:97-109`), the error only goes to
`console.error`, and en/vi have no keys for these codes. The user clicks Open and nothing happens. Also,
`pendingLink` is not cleared when a new run starts (ResponseView stays mounted across Regenerate/follow-up),
so the card can offer a link that is no longer in the answer. It is still the exact, user-confirmed URL, so
there is no security impact. Fix: show a translated notice; clear `pendingLink` in an effect on `answer === ""`.

**L2. History search: an older response can overwrite a newer query.** PLAUSIBLE
`history-app.svelte:21-33`. `history_list` runs in `spawn_blocking` (reads and decrypts the file on every query,
`history_commands.rs:81-111`). The 200 ms debounce and the `history:changed` reloads can overlap. The last
response to arrive wins, so results for "a" can show under the query "ab". Fix: a request counter, the same
pattern as `PopupSession.refreshes`.

**L3. Any `settings:changed` remounts the whole popup.** CONFIRMED
`popup-app.svelte:140-155,200` bumps `rendered` (inside `{#key rendered}`) on every settings change, not only
language/theme: a command toggle, a provider edit, a per-app rule. With close-on-blur off and an answer
showing, the ResponseView remounts: scroll goes back to the top, the link confirm is lost, and a mid-stream
answer flashes for one throttle tick. Fix: bump only when language or theme actually changed.

**L4. `reset()` does not invalidate an in-flight `session_view`.** PLAUSIBLE, low impact
`popup-session.svelte.ts:80-107`. `refresh()` compares the response to the id captured at request time and to
`refreshes`, which `reset()` never bumps. IPC responses (custom protocol) and events (eval) are not ordered
with each other. A response that arrives after `popup-hidden` puts the closed session's view (selection text,
answer) back into the hidden page's state. The next `popup-capturing` clears it, so nothing visible happens
today, but it breaks the "warm popup never holds the previous session" invariant. Fix: `this.refreshes++` (and
`providerLoads++` if wanted) in `reset()`.

**L5. `isLocalUrl` treats hostnames like `127.example.com` as local.** CONFIRMED, cosmetic
`ui/src/lib/provider-url.ts:8` (`host.startsWith("127.")`). The only effect is the label "API key (optional)".
Rust owns the real loopback and key-origin rules (`provider_admin.rs:131,247-261`). Fix: match
`/^127(\.\d{1,3}){3}$/`.

**L6. The release path skips CI's supply-chain gates.** CONFIRMED
`release.yml` runs neither `cargo-deny` nor `pnpm audit --prod` (both only in `ci.yml:43-44,91-102`), and
nothing requires the tagged SHA to be green on CI. Low, because publishing needs environment approval.
Fix: add both to `verify`, or check the CI status for `github.sha`.

## Verified non-issues (evidence)
- XSS: the only `{@html}` (`response-view.svelte:65`) takes `renderMarkdown` output, i.e. marked → DOMPurify
  with an allowlist (no img/style/on*; href must match `^https?://`). The click handler prevents navigation;
  `open_link` re-checks the scheme and rejects userinfo. `navigation_guard.rs` blocks off-origin navigation.
  CSP has `script-src 'self'`, `style-src 'self'`, and no inline styles or scripts in the `.html` files or the
  components. History, preview and error detail render as text.
- IPC: every popup/settings wrapper (argument names camelCase → snake_case, `Option<ModelPick>` ↔ `null`,
  `KeyInput` tag `kind`, `SettingChange` tag/content, `ApiFormat` `openai|anthropic`, return shapes)
  matches the Rust signatures. Refusal codes have `refused.*`, `notice.*` and `provider.error.*` keys, except
  `sessionLocked` (falls back to `refused.other`; the UI never calls while locked) and L1's link codes.
- Keymap: IME `isComposing` is respected; Esc goes through; digits only work in the command list; Enter is
  ignored on a button or select. A blocked default action is handled in Rust (`session_view.rs:144-146`).
  Browser accelerators are off for the popup (`webview_visibility.rs`).
- Remembered model: a deleted or unlisted pick falls back to Rust's filtered `savedPick`; read-only settings
  keep the pick in memory only; `model_pick_save` is quiet (no redraw loop).
- Key handling: changing the endpoint origin drops the saved key, for both Save and Test (`provider_admin.rs:131,260`).
- Signing fails closed: `sign-windows-file.ps1` exits 1 for every provider; the post-bundle check needs a valid
  Authenticode signature + timestamp and a `.sig`. `write-latest-json.mjs` refuses a key-id mismatch and the
  staging key (still embedded in `tauri.conf.json:75`, so releases are blocked until it is replaced, as
  intended). No `${{ }}` inside `run:` blocks, actions pinned by SHA, `persist-credentials: false`,
  `contents: read`.

## Recommended actions
1. H1: split the multi-command release steps (or add an exit check after each command).
2. M1: move signing/bundling into a separate job fed by artifacts; use `-NoProfile`.
3. M2, L1: show history-clear and link-open failures to the user.
4. L2–L6 when convenient.

## Unresolved questions
- Is it intended that a tag can be released from a SHA that never passed `ci.yml`? (L6)
- Vendor signing secrets are not passed to the "Sign and bundle" step env yet. Confirm they will be scoped to
  that step only once a vendor is chosen.
