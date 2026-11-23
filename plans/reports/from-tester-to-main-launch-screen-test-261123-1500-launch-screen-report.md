# Launch-screen change: test report (2026-11-23)

Status: DONE_WITH_CONCERNS
Summary: Launch-screen change passes fmt, clippy (-D warnings), svelte-check, UI tests (53/53), UI build and the new tests. Runtime smoke OK. Workspace `cargo test` red only due to pre-existing flaky `askanywhere-core providers::tests` (proven on clean tree).

## 1. CI checks

| Check | Result |
|---|---|
| `cargo fmt --all --check` | PASS (exit 0) |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | PASS (exit 0) |
| `cargo test --workspace --locked --no-fail-fast` | FAIL (exit 101). Only `askanywhere-core --lib` fails |
| `pnpm -C ui check` | PASS: 183 files, 0 errors, 0 warnings |
| `pnpm -C ui test` | PASS: 11 files, 53/53 tests |
| `pnpm -C ui build` | PASS. `launch-*.js` chunk emitted (1.40 kB) |

Cargo test counts (`--no-fail-fast`):
- askanywhere_lib: 84 passed, 0 failed
- askanywhere (bin): 0 tests
- askanywhere_core --lib: 150 passed, 8 failed (158 total)
- askanywhere_platform: 33 passed, 0 failed, 4 ignored
- log_privacy_canary_test: 1 passed (30 s)
- live_provider_test: 4 ignored
- real_clipboard_round_trip: 2 ignored
- doctests: 0 run, 1 ignored

vswhere message in wrapper output is noise from vcvars; cargo still ran.

## 2. Pre-existing core flake (proven)

Stashed all changes (`git stash push -u`), ran `cargo test -p askanywhere-core --locked --lib` 3 times on the clean tree, then popped.

| Run | Result | Failing tests (examples) |
|---|---|---|
| clean 1 | 152 pass / 6 fail | no_key_sends_no_authorization, garbage_is_a_bad_response, ... |
| clean 2 | 154 pass / 4 fail | non_streaming_reply_in_both_formats, reasoning_progress_..., ... |
| clean 3 | 152 pass / 6 fail | connection_test_reports_a_bad_key, redirects_are_not_followed, ... |

Failing set changes every run. Same flake with the change applied (4 to 8 failures across runs). `git diff -- crates` empty. Conclusion: pre-existing, nondeterministic, not caused by this change.

Restore verified: `git status --short` identical before/after; tracked diff byte-identical to pre-stash patch; stash list empty.

## 3. Runtime smoke (`pnpm tauri dev` via VS vcvars wrapper)

- `launch screen shown` logged at 08:12:10Z (AskAnywhere started, popup ready at +0.4 s). Onboarding guide did not open (no onboarding lines in new log segment). Launch screen path taken.
- No `launch screen not created` in new log lines. No `launch screen not closed` or `timer not started` warnings. No WARN/ERROR lines in new segment.
- Second launch: ran `target\debug\askanywhere.exe` again. Log: `second launch; instance already running` then `launch screen shown`. Second process exited; one instance remained.
- Stopped all processes I started (dev tree, debug app). Verified none left.

Not verified at runtime: visual window appearance, the 3 s auto-close (success path logs nothing), `--autostart` skip path (only unit-tested arg parsing).

Mistake: first `pnpm tauri dev` was started without vcvars. Killed its tree (PID 3304) within ~1 min; no test results were taken from it.

## 4. New tests confirmed

- `launch_screen::tests::*` (4): autostart_flag_is_found_anywhere_in_the_arguments, other_launches_are_not_autostart, fragment_carries_language_theme_and_encoded_hotkey, fragment_without_settings_or_hotkey_falls_back_to_system. All pass.
- `ipc_acl_tests::the_launch_screen_may_only_close_itself`: pass.
- `ui/src/launch/launch-params.test.ts` (4): pass.

## Concerns / recommendations

1. Workspace `cargo test` not green: core `providers::tests` flake blocks CI. Fix or quarantine separately (out of scope here). Likely timing or shared state in test server/fixtures; not investigated.
2. `show()`, `close()`, timer and second-launch wiring have no automated tests (need Tauri runtime). Only pure helpers covered. Consider a smoke/e2e step for auto-close.
3. Concurrency: during this run another session's cargo processes (`cargo clippy -p askanywhere`, `cargo check`, `rt.cmd`, PIDs 17704, 13228, 20240, 13764, 23528) were active on the same repo. Not touched. Stash window overlapped them. Core-clean results should be re-run if in doubt.
4. Backup: untracked-file tar in scratchpad failed. Stash `-u` held the untracked files (verified in stash^3 before pop). Patch saved: `C:\Users\NGOVIE~1\AppData\Local\Temp\claude\48e1cc3281d087e1\bb2af95a-88f6-4bfc-9585-446c9e03ae89\scratchpad\tracked-changes.patch`.
5. Scratch files: `C:\Users\NGOVIE~1\AppData\Local\Temp\claude\48e1cc3281d087e1\bb2af95a-88f6-4bfc-9585-446c9e03ae89\scratchpad\run-in-vs.cmd` (vcvars wrapper), logs in same folder.

## Unresolved questions

- Is the core `providers::tests` flake already tracked? Not found in repo docs checked.
- Does the launch window actually close at 3 s and render correctly? Needs visual check by user.
