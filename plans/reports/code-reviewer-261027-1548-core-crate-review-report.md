# Core crate production-readiness review (askanywhere-core)

Date 2026-10-27 · Scope `crates/askanywhere-core/**` (~8.1k LOC) · Focus d1ca702 + privacy/security/robustness.
Read-only, no cargo runs. Each finding traced in code; confidence CONFIRMED (traced) / PLAUSIBLE (depends on server or user behaviour).

## Overall
Solid base: redaction types hold up (SensitiveText/Image Debug, ProviderError has no URL, reqwest errors mapped to enums, panic hook withholds payload); HTML sanitizer escapes all text/HTML events and gates links on scheme + user text; settings store is single-writer with tmp+fsync+replace, read-only on corrupt/newer files; SSE parser handles splits inside UTF-8 and CRLF; key bound to origin; redirects off; loopback-only http, no proxy for loopback. No Critical found. Main gaps: import can remove local privacy rules; streams have no total bound; some stream-end edge cases misreport.

## High

1. **Import silently removes the user's own app blocks / terminal marks** — CONFIRMED
   `settings_import_export.rs:98-102` filters imported rules only with `own.relaxes(preset_rule(exe))`; `app_rule_schema.rs:106-111` compares against the *preset*, not the current local rule. Then `BTreeMap::extend` replaces the whole local override.
   Scenario: user blocked `mybank.exe` (no preset → `AppRule::UNKNOWN`, blocked=false). Imports an older export holding `{"mybank.exe":{"newline_key":"enter"}}` or `{"blocked":false}` → `relaxes` = false → local `{blocked:true}` overwritten → app's text captured and sent again. Same for user-set `risk_class: Terminal` on an unlisted console. Contradicts the module's "a file may make capture more private, never less" stance (`capture_uia_only |=` at :95).
   Fix: per key, `relaxes` against `current.app_rules.get(exe).map_or(preset, |own| own.apply(preset))`, or merge field-wise keeping `blocked: Some(true)` / Terminal from local. Add test: local block on unknown app survives import.

## Medium

2. **Endpoint query now allowed; credentials in query land in settings.json, .bak and exports** — PLAUSIBLE
   d1ca702 dropped `url.query().is_some()` rejection (`http_client_policy.rs:29-43`). Userinfo creds are refused (`:31-33`) for exactly this reason, but `?key=…`, `?api-key=…`, `?token=…` (gateways, Gemini-native-style proxies) pass, get stored by `ProviderConfig::normalized` (`provider_config.rs:203-208`) in plain JSON, copied to `.bak`, and exported verbatim (`settings_import_export.rs:26-29`) — module doc claims "API keys are never in it". Also shown in UI / sent to another PC on import.
   Fix: refuse (or warn) query params whose name matches `key|api[-_]?key|token|secret|sig|password` (case-insensitive); keep `api-version` etc. Test both.

3. **Streaming answers are unbounded in time and memory** — PLAUSIBLE
   OpenAI format never sends a limit (`openai_chat_protocol.rs:19,31`; `provider_config.rs:45` "sent in the Anthropic format"). Idle timer resets on every chunk (`stream_driver.rs:243-247`), there is no overall deadline and no byte cap (only non-stream `MAX_BODY`, `:22,139`). SSE `data` lines also accumulate without cap across lines (`sse_stream_parser.rs:51-57`; per-line cap only).
   Scenario: Ollama/llama.cpp model in a repetition loop (default unlimited predict) streams for minutes → answer string, UI and paste grow without bound until user hits Stop; a hostile endpoint can send `data:` lines forever with no blank line.
   Fix: cap total streamed text (e.g. 1–2 MB → `ProviderError::CutOff`) in `Answer::handle`; cap accumulated `data` in `SseParser::field` → `BadResponse`. Optionally send `max_tokens` for OpenAI format when user set a non-default value.

4. **Finished answer reported as Timeout when server holds the stream open** — CONFIRMED logic / PLAUSIBLE trigger
   `stream_driver.rs:249` `Err(_) => answer.fail(Timeout)` ignores `answer.finished`; only body EOF honours it (`:250`).
   Scenario: server sends `finish_reason:"stop"` (or Anthropic `message_delta end_turn`) then neither `[DONE]`/`message_stop` nor close (some proxies keep chunked stream open) → user waits 60 s, then gets Failed/timeout on a complete answer (state Failed, history not saved as Done).
   Fix: `Err(_) if answer.finished => answer.stopped = true`. Add scripted-server test.

5. **History file not self-healing** — CONFIRMED
   a) Torn-line repair runs only on the first append of a run (`history_store.rs:168-175`). If `write_all` fails mid-line later (disk full, AV lock), `*lines` stays stale and the next append is glued onto the partial line → both entries undecodable, and `delete(id)` cannot find the new id (`line_id` returns the old id).
   b) `read_to_string` (`:290-295`) fails on any invalid UTF-8 byte → `entries()`, `entry()`, `delete()` and every `append` error forever; only Clear recovers.
   Fix: on append error set `*lines = None` (re-check torn next time); read with `fs::read` + `String::from_utf8_lossy` (lines are ASCII base64, bad lines are skipped by decode anyway).

## Low

6. **Empty `data:` event kills the stream** — PLAUSIBLE. `sse_stream_parser.rs:33` dispatches `Some("")`; `parse_json("")` / Anthropic `from_str("")` → `BadResponse`. SSE spec: empty data buffer is not dispatched. Gateways sending `data:\n\n` heartbeats fail every request. Fix: `events.extend(self.data.take().filter(|d| !d.is_empty()))`.
7. **Server ignoring `stream:true` gives misleading `stream` error** — PLAUSIBLE. JSON body has no `data` lines → EOF without finish → `ProviderError::Stream` (`stream_driver.rs:251`) "connection broke"; Test connection (non-stream, `mod.rs:165`) passes, so user can't diagnose. Fix: check `Content-Type` in `stream()`; if `application/json`, parse via `parse_reply` or return `BadResponse` with a hint to turn streaming off.
8. **Link allowlist is substring, not exact URL** — CONFIRMED. `markdown_to_sanitized_html.rs:120` `input.contains(url)`. User text `https://bank.com.vn/login` → model link `https://bank.com` gets a live `<a>` in Word/Outlook paste (different registrable domain); module doc promises "exact URL". Fix: extract URLs from inputs (split on whitespace/`<>()"'`) and compare for equality.
9. **Partial-chunk events dropped on parser error** — CONFIRMED, minor. `SseParser::push` returns `Err` and discards events completed earlier in the same chunk (`sse_stream_parser.rs:31`), so the last valid text piece before a bad line is lost. Fix: return completed events with the error, or stop at the bad line.
10. **No cap on provider count** — CONFIRMED. No `MAX_PROVIDERS` anywhere; a 1 MB import (`MAX_IMPORT_BYTES`) can add ~thousands of providers (`settings_import_export.rs:59-73`), each a model-picker row. Fix: cap (e.g. 50) in `upsert_provider`/merge, count overflow as skipped.

## Scout notes (checked, no defect)
- Redaction: no `Debug`-logging of Settings/ProviderConfig/ChatRequest in prod code (grep src-tauri + core); `SettingsError::Io` shows OS message only; settings parse errors never logged.
- URL policy: `localhost.evil.com`, `::ffff:127.0.0.1`, userinfo, fragments all refused; `origin()` IPv6/port OK; client choice by `is_loopback` in `src-tauri/src/provider_setup.rs:104-108`.
- Legacy drop: v1/no-version files drop base_url providers + refs; same-id listed provider kept; imports never inherit dropped keys. Stale-run pieces handled by run ids in shell (`session_store/runs.rs:176`). Empty paste guarded (`session_store/apply.rs:78`).
- `limit_input` cuts on char boundary; nonce fence checks selection+prompt.

## Recommended actions (priority)
1. Fix #1 (+ test). 2. #4 one-liner, #6 one-liner. 3. #3 caps. 4. #2 query-credential guard. 5. #5 history robustness. 6. #8, #7, #9, #10.

## Unresolved questions
- Legacy drop deletes the old providers' API keys from Credential Manager (per d1ca702). Keys are often shown only once by vendors; was keeping them (or letting the user see/copy before deletion) considered? Product decision, not changed here.
- Is a total answer cap acceptable product-wise (very long translations)? Pick the limit.
- Should OpenAI-format requests send `max_tokens`/`max_completion_tokens` when the user sets it? Some servers reject unknown params — product call.
