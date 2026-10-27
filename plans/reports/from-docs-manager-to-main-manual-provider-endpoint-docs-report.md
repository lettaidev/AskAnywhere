# Docs report: manual provider endpoint URL (2026-10-27)

Status: DONE

## Changed

- `README.md`: Status paragraph, EN and VI install paragraphs. Provider names and Gemini link removed. Now says: typed by hand (name, API format, complete endpoint URL, optional key, models); no provider suggested. EN and VI kept in sync.
- `docs/system-architecture.md`:
  - onboarding row: Gemini link removed; capability no longer lists `open_link`.
  - `open_link` is popup-only.
  - request URL = endpoint URL as typed; format decides body/headers only.
  - settings `schema_version` 2.
  - providers: `endpoint_url`, no default API format, URL rules.
  - new bullet: schema 1 files dropped (`legacy_provider_drop.rs`), keys deleted at start, `.bak` kept, read-only files untouched.
  - keys bound to endpoint URL origin.
  - import: old `base_url` providers skipped and counted.
  - AI tab: presets, endpoint preview, model listing removed; Test connection = one small request, `max_tokens` 16 (Anthropic), no `/models`.
- `docs/privacy-statement.md`: "Test connection / model list" → "Test connection".
- `docs/project-overview-pdr.md`: provider scope line, Gemini mention removed.
- `docs/development-roadmap.md`: dated 2026-10-27 changelog entry.

## Verified against code

- `src-tauri/capabilities/onboarding.json`: no `open_link`; `popup.json` has `allow-open-link`.
- `check_endpoint_url`: refuses credentials, fragment, non-loopback `http`, other schemes.
- `legacy_provider_drop.rs`: `ENDPOINT_URL_SCHEMA = 2`; `base_url` entries and the single `provider` field dropped.
- `PING_MAX_TOKENS = 16`; Anthropic `x-api-key` + `anthropic-version`; OpenAI Bearer.
- `ASKANYWHERE_LIVE_ENDPOINT_URL` in `live_provider_test.rs` header (no docs mention of the old name remained).

## Verification grep

`base url|base_url|preset|gemini|model list|LIVE_BASE_URL|ollama|lm studio|openrouter|deepseek|open_link` over README.md and docs/. Remaining hits are intended:
- app-rule `presets` (`builtin_app_presets`), not provider presets;
- "no presets" statements;
- `base_url` in migration notes;
- `open_link` in the popup-only line.

Line counts: all files under 800 (max `system-architecture.md` 363).

## Not changed

- Code, plans, `.claude`, other files.

## Unresolved questions

1. `docs/privacy-statement.md` VI section has no row for Test connection. Pre-existing gap; not added. Add one?
2. `docs/system-architecture.md` module table does not list `legacy_provider_drop.rs`. Left out; described in the settings bullet. Add a row?
3. Import wording "counted as skipped" and the exact drop notice text come from the plan, not checked in UI strings (`ui/src/lib/i18n`).
4. "Models list, one default" is still described as the models field; confirm the form has no other provider fields the docs omit.
