# Test report: manual provider endpoint URL (plan 261027-1437)

Date: 2026-10-27. Env: Windows 11, VS 2022 BuildTools vcvars64 (via Git Bash + cmd wrapper; no PowerShell tool available). Scope: uncommitted changes, full Rust workspace + UI.

## Results

| Step | Result |
|---|---|
| `cargo fmt --all --check` | PASS (exit 0) |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS (exit 0, no warnings) |
| `cargo test --workspace` | PASS. 268 passed, 0 failed, 11 ignored |
| `pnpm -C ui check` | PASS. 179 files, 0 errors, 0 warnings |
| `pnpm -C ui test` | PASS. 10 files, 49 tests |
| `cargo deny check` | PASS. advisories, bans, licenses, sources ok |

Per suite (cargo test): app lib 79 pass; core lib 156 pass; core `log_privacy_canary_test` 1 pass; platform lib 32 pass (4 ignored, interactive/real OS). Ignored, not run: `live_provider_test` (4, per instruction), real clipboard (2), doc test (1).

Build time: ~27 s test run, incremental. No slow tests flagged (slowest suite 0.52 s).

## New tests: all ran and passed

- `settings::legacy_provider_drop::tests::*` (4)
- `settings::settings_store::tests::base_url_providers_of_earlier_files_are_dropped_and_rewritten_away`
- `settings::settings_import_export::tests::providers_of_earlier_builds_are_skipped`
- `providers::tests::requests_go_to_the_endpoint_url_as_typed`
- `providers::tests::connection_test_*` (4) + `provider_admin::tests::connection_test_uses_the_saved_key_only_for_the_same_provider_and_origin`
- `providers::http_client_policy::tests::keeps_path_and_query_as_typed`
- `provider_admin::tests::keys_of_earlier_providers_are_deleted_at_start_and_the_file_rewritten`
- `ipc_acl_tests::*` (10, incl. `the_first_run_guide_may_only_set_up_a_provider`, `popup_cannot_invoke_non_granted_core_command`)

No failing tests. Nothing to quote.

## Coverage vs plan acceptance criteria

| # | Criterion | Status |
|---|---|---|
| 1 | Requests to exact endpoint, both formats, incl. query | PASS after fix. Anthropic + query was missing; added case. OpenAI query already covered |
| 2 | Form: no preselect, save/test refused without format | GAP. UI logic present (`provider-form.svelte` L98, L126), no component test (no testing-library; jsdom only, 7 lib tests). Manual only |
| 3 | Test connection = one small request, "Connected", 404 hint | Core covered (request shape, 404, bad key, bad reply). "Connected" text and hint wording not UI-tested |
| 4 | Old `base_url` providers dropped, rewritten, keys deleted | PASS. Covered by legacy drop, store rewrite, app-start key delete |
| 4a | Read-only store skips key cleanup | GAP, now closed. Added `provider_admin::tests::a_read_only_file_keeps_the_keys_of_its_earlier_providers` |
| 5 | Import of old export: counted skipped, current keys untouched | Partly covered before. Added `an_earlier_provider_in_an_import_leaves_a_current_one_with_its_id_alone`. Import path (`settings_admin.rs`) has no key-store access, so keys untouched by design |
| 6 | No Gemini link, no provider names in UI/README | UI PASS (grep of `ui/src` clean, onboarding capability has no `allow-open-link`). README FAIL, see Critical issues |
| 7 | fmt, clippy, test, pnpm check, pnpm test | PASS |

## Changes made by tester (test-only)

1. `crates/askanywhere-core/src/providers/provider_stream_tests.rs`: added `(ApiFormat::AnthropicMessages, "/v1/messages?beta=true")` to the `requests_go_to_the_endpoint_url_as_typed` case list.
2. `crates/askanywhere-core/src/settings/settings_import_export.rs`: added test `an_earlier_provider_in_an_import_leaves_a_current_one_with_its_id_alone`.
3. `src-tauri/src/provider_admin_tests.rs`: added test `a_read_only_file_keeps_the_keys_of_its_earlier_providers`.
4. This report: `plans/reports/from-tester-to-main-manual-provider-endpoint-test-report.md`.

No production code touched. Post-change rerun: fmt, clippy, test all pass (app lib 78→79, core 155→156).

## Critical issues

- **README still names providers and links Gemini key** (acceptance 6 fails). `README.md` L19-21 ("OpenAI, Anthropic, Gemini ... links to a free Gemini key") and L55-56 (VI equivalent, Gemini link). `README.md` not in `git status`, so phase 3 README edit never landed. Fix: update EN + VI sections.

## Recommendations

1. Fix README (above) before merge.
2. Add UI test for provider form gating (no format → save/test refused; "Connected" shown on success) if a component test harness is accepted. Otherwise keep manual checklist from phase 3.
3. Plan status stale: `plan.md` says `in-review`, all phases `pending`. Update after README fix.

## Unresolved questions

- `cargo deny check` returned exit 1 on first invocation (via pipe, output empty). Rerun to a log file exited 0 with all four sections ok. Cause of first failure not identified; likely invocation artifact. Confirm on CI.
- Legacy `base_url` with unparseable URL: key cannot be named, so its key is not deleted (`key_name` None). Assumed impossible since such URL could not be saved before. Confirm.

Status: DONE_WITH_CONCERNS
Summary: All Rust gates and UI gates pass; 3 tests added for real gaps (Anthropic query string, read-only key-cleanup skip, import with same-id provider). README still lists providers and Gemini link, failing acceptance 6.
Concerns/Blockers: README.md not updated (acceptance 6). Provider form gating has no automated test.
