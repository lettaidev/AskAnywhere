# Review: crates/askanywhere-core/tests/live_provider_test.rs

## Verification
- `rustfmt --edition 2024 --check` on file: clean
- `cargo clippy -p askanywhere-core --tests`: clean, no warnings
- `cargo test -p askanywhere-core --test live_provider_test` (no --ignored): links on this shell, 3 ignored, 0 failed
- Public API only: compiles as an integration test, so it can only reach `pub` items. No production edits needed for it. Whole tree is uncommitted, so git can't confirm "no prod change" per file.

## Acceptance criteria
- (a) coverage: met. Command, regenerate, follow-up, cancel, 401/403, 400/404, connect, timeout, recovery all present.
- (b) key never printed: met. `Live` has no Debug derive. `ProviderError` Debug redacts `detail` (SensitiveText). `unwrap()` panics show redacted Debug only. `unwrap_err()` on Ok shows only model text. Offline case sends `None` key, so the real key never goes to 127.0.0.1:9. Bad-key case sends a fake key to the configured origin only.
- (c) public API only: met
- (d) no flaky assertions against a correct provider: PARTIAL, see M2, M3, L1, L2
- (e) style: met. Comment density and naming match openai_compatible_provider_tests.rs.
- (f) fmt/clippy: met

## Findings

### Medium
- **M1, L47-60 and L172-229: a new reqwest Client per `provider_with`, so "recovery" proves little.** The app keeps one long-lived client per loopback class (src-tauri/src/app_state.rs:13-18, provider_setup.rs:62) and shares its pool across requests. Here every bad-key, bad-model and timeout provider gets its own pool. The final `live.provider()` also builds a fresh client, so "same app keeps working after every failure" is never tested on a shared pool. The cancel test reuses one provider, which is fine.
  Fix: build the remote client once (store `client: HttpClient` in `Live`, built from `is_loopback(base_url)`) and pass `client.clone()` into each provider. Use `build_client(true)` only for the 127.0.0.1:9 case. `provider_with` then actually uses `self`.
- **M2, L214-226: the 50 ms first-token timeout can lose against a local server.** The doc (L9) explicitly supports local servers. Warm Ollama or LM Studio with a small model on loopback can return the first token in under 50 ms. Then `unwrap_err` panics even though the provider is correct.
  Fix: `first_token: Duration::from_millis(1)`. A TCP connect plus generation can't finish in 1 ms, so the result is deterministic.
- **M3, L192-206: the bad-model assertion assumes the server validates `model`.**
  - llama.cpp `llama-server` (single model) ignores `model` and returns 200, so `unwrap_err` panics.
  - FastAPI-style servers return `{"detail":..}`, which gives `detail: None` and fails the `Some(_)` match.
  - Some servers return 422.
  - This breaks (d) for the local servers the doc advertises.
  Fix: on Ok, `println!("  server ignores model; skipped")`. Accept `400 | 404 | 422`. Either assert `detail.is_some()` only for hosted providers (when a key is set), or limit the doc to "hosted OpenAI-compatible APIs".
- **M4, L150-158: the drop-timing assertion is a phantom check.** `drop(BoxStream)` is a synchronous destructor that runs in microseconds whatever the network does. `< 500ms` can't fail, and the test name "stops promptly" claims more than it shows. The real close check already exists in openai_compatible_provider_tests.rs:221 (`dropping_the_stream_closes_the_connection`).
  Fix: drop the timing assert (keep the print if useful) and rename to e.g. `cancel_mid_answer_then_next_request_works`. The follow-on request (L160-163) is the part that tests something real.

### Low
- **L1, L146 and L157: `assert_eq!(received, 5)` assumes at least 5 text events.** Providers that batch large chunks (e.g. Gemini's OpenAI-compatible endpoint) can send fewer, so the stream ends early and the assert fails. Fix: break after the first piece, or `assert!(received >= 1)`.
- **L2, L123: `contains("PINEAPPLE-42")` breaks on harmless variations.** Models sometimes write U+2011 (non-breaking hyphen) or change the case. Fix: normalize first, e.g. `word.to_uppercase().replace(['\u{2010}', '\u{2011}', '\u{2013}'], "-").contains("PINEAPPLE-42")`.
- **L3, L97-98 and L105: the comment overstates what the input tests.** It says multi-byte Vietnamese must survive, but the input is ASCII with no diacritics. The U+FFFD check only means something if the model happens to add diacritics. Fix: use diacritic input with a real error, e.g. `"Tôi đi học muộn vì trời mưa to, tôi xin lổi cô giáo"`, and run the U+FFFD check on `again` too. The unit test already covers split multi-byte characters (provider_tests.rs:113-114), so this is low.
- **L4, L94/L136/L169: early return is silent.** With `--ignored` but no env (or `_MODEL` missing or misspelled), all 3 tests show "ok" while covering nothing. Keep the requested early return but print a reason, e.g. `println!("skipped: set ASKANYWHERE_LIVE_BASE_URL and ASKANYWHERE_LIVE_MODEL")`, inside `live()` on None.
- **L5, L208: the "port 9 is closed" assumption.** Windows "Simple TCP/IP Services" listens on port 9 (discard). The request would then hang for 30 s and end in `Timeout`, not `Connect`. Rare; a nit. Alternative: bind a `std::net::TcpListener` on `127.0.0.1:0`, read its port, drop it, then connect. That still has a small race but needs no assumption.
- **L6, L4-6 doc: the example uses POSIX env syntax with the key inline.** That lands in shell history on a Windows-first project. Nit: add a PowerShell form, e.g. `$env:ASKANYWHERE_LIVE_API_KEY = Read-Host -MaskInput`.
- **L7, L30/L36: key held as a plain `String`.** It is never printed, so this is acceptable for a test. Optional: wrap it in `SecretString` at read time to match the crate's convention.

## Recommended actions (priority)
1. M2: 1 ms timeout
2. M1: share one client
3. M3: tolerate servers that ignore the model, or limit the doc to hosted providers
4. M4: remove the phantom timing assert and rename
5. L1-L4: loosen the piece count, normalize the code word, use diacritic input, print the skip reason

## Unresolved questions
- Is the live test meant to support local servers (doc L9) or only hosted providers? This decides the fix for M2/M3.
- The model id `deepseek-flash` was reported as verified by the caller; not re-checked here (no key, network test not run).

Status: DONE_WITH_CONCERNS
Summary: Test compiles and is fmt/clippy clean, 3 ignored; key handling is safe and coverage meets (a). Some assertions can fail against correct local/batching providers (50 ms timeout, bad-model, piece count, code-word match), the drop-timing assert checks nothing, and building a new client per provider weakens the recovery claim.
Concerns/Blockers: Scope of supported providers (hosted vs local) needs a decision before fixing M2/M3.
