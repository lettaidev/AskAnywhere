# Code Standards

## Naming & layout

- Rust: `snake_case` files/modules, one concern per module; keep files < ~200 LOC.
- TS/Svelte: `kebab-case` files (`popup-app.svelte`, `popup-keys.ts`); feature folders under
  `ui/src/<window>/`, shared code in `ui/src/lib/`.
- Platform code lives only in `askanywhere-platform` (Windows under `src/windows/`). Core
  never imports `windows` or `tauri` — CI fails if they appear among core's direct deps
  (transitive `windows-sys` via tokio/parking_lot is expected).

## Redaction (non-negotiable)

- User-authored text (selection, prompt, AI output) is always `SensitiveText`. Read it only
  via `.expose()` at the point of use; never pass that to `tracing`, `format!` for errors,
  or panic messages.
- API keys are `secrecy::SecretString` (no `Display`, redacted `Debug`).
- Log metadata only (lengths, enum variants, durations, URL scheme). Never log URLs, argv,
  window titles or clipboard contents. Log `reqwest` errors via `.without_url()`.
- Panic payloads are never logged (custom panic hook logs location only).

## FFI

- Every `extern "system"` callback body is wrapped in `ffi_guard!(default, { … })`, and so is
  any closure we hand to a plugin that calls it from a Win32 callback (e.g. single-instance).
- Use `parking_lot` locks (no poisoning). Every `unsafe` block has a `// SAFETY:` comment.

## IPC

- Add a command → list it in `APP_COMMANDS` (`src-tauri/build.rs`) → grant
  `allow-<command>` only in the capability file of the window(s) that need it → add a typed
  wrapper in `ui/src/lib/ipc.ts`.
- Never grant settings/secrets commands to `popup`. Add an ACL test for new sensitive
  commands (pattern in `src-tauri/src/lib.rs`).

## UI

- No inline scripts/styles (CSP). Prefer no UI component libraries.
- Treat LLM output as untrusted HTML: render only through the sanitizer allowlist _(planned)_.

## Dependencies

- Licenses must pass `deny.toml` (no GPL/AGPL/LGPL). Lockfiles committed.
- Do not adopt releases younger than 1 day. npm: enforced by pnpm 11's default
  `minimumReleaseAge` (never add `minimumReleaseAgeExclude` entries). Crates and CI actions:
  manual rule — check publish dates before bumping (`cargo update -p <crate> --precise`).
  Pin CI actions by commit SHA.

## Quality gates

`cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`, `cargo deny check`,
`pnpm audit --prod`, `pnpm -C ui check`, `pnpm -C ui test`, `pnpm tauri build`.
Conventional commits, no secrets, no AI attribution.
