---
status: completed
created: 2026-10-27
---

# Manual provider config with full endpoint URL

Remove provider presets; every provider is typed by hand. The URL field becomes the
complete endpoint URL, used as is: the API format decides request body, headers, stream and
error parsing, never the URL.

## Decisions (user, 2026-10-27)

- Endpoint URL used exactly as typed (no path appended or stripped; whitespace trimmed,
  `Url` normalization of host case only).
- Test connection = one tiny chat request to the endpoint with the default model. No
  `/models` listing, no server model suggestions.
- Saved providers of earlier builds (and providers in old export files) are dropped, with
  their API keys. User re-adds them by hand.
- Query strings allowed (`?api-version=…`). Still refused: credentials in URL, `#fragment`,
  plain `http` to a non-loopback host, non-http(s) schemes.
- No preselection: new provider form starts with no API format chosen; user must pick one.
- No provider suggestions anywhere: preset dropdown, Gemini free-key link, provider names in
  hints all removed.

## Phases

| # | Phase | Status |
|---|-------|--------|
| 1 | [Core: endpoint URL, protocols, test, legacy drop](phase-01-core-endpoint-url-and-legacy-drop.md) | done |
| 2 | [App shell: IPC, key cleanup on start](phase-02-app-shell-ipc-and-key-cleanup.md) | done |
| 3 | [UI, i18n, docs](phase-03-ui-i18n-and-docs.md) | done |

Order: 1 → 2 → 3 (each depends on the previous contract).

## Acceptance criteria

1. Requests go to exactly the saved endpoint URL for both formats (incl. query string).
2. Add-provider form: no "Start from" dropdown, no endpoint preview, no format preselected;
   save/test refuse until a format is picked; fields = name, format, endpoint URL, API key
   (optional), models (+default), advanced (streaming, first-token timeout, max tokens for
   Anthropic).
3. Test connection sends one small chat request with the default model; success → "Connected";
   failure → existing error text (404 hint says "endpoint URL").
4. Settings with old `base_url` providers load (not read-only): those providers, their command
   model choices, default, popup pick and API keys are gone; the file is rewritten without them.
5. Importing an old export: its `base_url` providers are counted as skipped; current keys untouched.
6. First-run guide has no Gemini link; no provider names in UI hints/README.
7. `cargo fmt --check`, `clippy -D warnings`, `cargo test --workspace`, `pnpm -C ui check`,
   `pnpm -C ui test` all pass.

## Review follow-ups (2026-10-27)

- Legacy drop only for files with `schema_version` missing or < 2; a `base_url` entry in a v2
  file is damage (file unreadable, read-only), never a silent drop.
- Endpoint hint warns: key goes in the API key field, not the URL (query strings are stored
  in `settings.json` and exports).
- Onboarding lost `open_link` (only the Gemini link used it).
- Not done (open): one-time notice for upgraders whose providers were dropped; Anthropic
  servers that force thinking may refuse the 16-token Test request; form gating has no
  component test (no harness).
- Reports: `plans/reports/from-code-reviewer-to-main-manual-provider-endpoint-review-report.md`,
  `plans/reports/from-tester-to-main-manual-provider-endpoint-test-report.md`.

## Out of scope

- Model listing / discovery from server; per-provider extra headers; new API formats.
- Downgrade support (older builds open a v2 file read-only, as for any newer schema).

## Contract changes (intentional)

- `settings.json`: provider `base_url` → `endpoint_url`; `schema_version` 1 → 2.
- IPC: `ProviderInput/View.baseUrl` → `endpointUrl`; `provider_test` resolves `null`
  (no `TestView`).
- Live test env: `ASKANYWHERE_LIVE_BASE_URL` → `ASKANYWHERE_LIVE_ENDPOINT_URL`.
- Core: `check_base_url` → `check_endpoint_url`; `Provider::list_models` removed;
  `ConnectionCheck` removed.
