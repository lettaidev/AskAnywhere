# Code review: phase 1 (core image request path)

Scope: `git diff` in `crates/askanywhere-core`, `src-tauri/src/session_view.rs` + untracked
`sensitive_image.rs`, `image_prompt_builder.rs`, `providers/provider_error_tests.rs`.
Checked against `phase-01-core-image-request-path.md` and `docs/code-standards.md`. fmt/clippy/tests
were already green per lead; not re-run (findings come from reading the code and checking the classifier by hand).

## Verdict
The code is tight and well scoped. There is one real regression, in classifier precedence, and it
affects text-only sessions. Everything else is low severity.

## Findings (by severity)

### MEDIUM-1: the image arm outranks `about_model`, so text-only "model not found" errors become `imageNotSupported`
`crates/askanywhere-core/src/providers/provider_error.rs:192-204` (arm at :194). `says()` searches the
provider *message*, and model-not-found messages repeat the model id. "multimodal" and "multi-modal" appear in
real model ids. Example: `microsoft/phi-4-multimodal-instruct` on NIM, Azure Foundry and OpenRouter.
- OpenAI-style 404 `"The model `phi-4-multimodal-instruct` does not exist"`: was `modelNotFound`, now `imageNotSupported`.
- DeepSeek 400 `"... but you passed phi-4-multimodal."`: same flip. Ollama `model "x-multimodal" not found`: same.
- This happens on **text** sessions, which are live today. Until phase 4 adds the i18n key, `error-text.ts`
  falls back to `error.internal` and the Settings link from `SETUP_ERRORS` is lost. After phase 4 the user is
  told "this model can't read images" when the model name is simply wrong.
- Fix: move `_ if image => ImageNotSupported` to **after** `_ if about_model` and keep it before `context` and
  `404`. I checked all 7 positive fixtures in `provider_error_tests.rs:72-88` by hand: none of them meets
  `about_model`. OpenRouter has no "model" in its message. The OpenAI, LM Studio and Ollama messages contain
  "model" but none of the not-found phrases and no `not_found` kind. DeepSeek and Groq contain no "model". So
  all positives and negatives still pass, and the OpenRouter-404 reason for the current order still holds.
  Add a regression test, e.g. a 404 `The model `phi-4-multimodal-instruct` does not exist` must give
  `ModelNotFound`. Optionally also narrow `"multimodal"` to `"not a multimodal"` (vLLM wording).
- An optional second safeguard: the shell knows whether the request carried an image. It could downgrade
  `ImageNotSupported` to `BadRequest` on text requests.

### LOW-1: an `image_url` match also catches image-validation errors from models that *do* read images
`provider_error.rs:184-193`. On OpenAI-compatible servers, a vision model that rejects a malformed data URL
names the parameter path (`...content[1].image_url.url`) in the message or `param`. Some also put `image_url`
in `code`, which feeds `kind`. Either way the user is told to pick another model. The likelihood is low
because we encode PNG/JPEG ourselves. I have not verified the exact OpenAI wording. A negative test could pin
this down if a real body is available.

### LOW-2: image words outrank `500..=599 => Server`
`provider_error.rs:194` vs `:200`. A 5xx such as a vLLM "multimodal processor" crash is labelled
`imageNotSupported` (permanent) instead of `server` (retryable). The Ollama 500 fixture needs the current order,
so this is accepted. It only affects image sessions. Noted, not blocking.

### LOW-3: a zeroization gap in `data_url()` that is cheap to close
`crates/askanywhere-core/src/sensitive_image.rs:88-94`. `format!` starts with a small capacity estimate
(about 26 bytes) and reallocates repeatedly while writing the base64 of up to 5 MB. Every abandoned buffer is
freed without being zeroed, so `Zeroizing` here protects only the final copy. Fix: compute the exact length
(`mime.len() + 13 + b64.len()`), use `String::with_capacity`, then `push_str`.
The comment "dropped once sent" (`openai_chat_protocol.rs:371-372`, `anthropic_messages_protocol.rs:193-195`)
is slightly off. The JSON `Value` copy is dropped at the end of `Provider::chat` (`providers/mod.rs:215-220`).
`serde_json::to_vec` then makes a serialized copy, with its own growth reallocations, and that copy lives in the
reqwest body until the request finishes. Neither copy is zeroed. This is acceptable as documented, but the
comment should say "not zeroed" rather than imply cleanup.

### LOW-4: the golden tests were not committed before the change (plan step 1)
`git log` shows no separate commit. The tests sit in the same uncommitted diff as the change, so their
"pre-change" status is unproven. Checked by reading the code: the `None` branch `text.into()` produces the same
`Value::String` that `json!` produced from `&str`. Key order is sorted (serde_json has no `preserve_order`), so
the golden strings would also have matched the old code. Process gap only, no defect.

### LOW-5: `screen_hotkey` import relies on a shell re-check that does not exist yet
`settings_import_export.rs:48-49,83`. The doc comment now says the caller registers the hotkeys and restores
the old one if registration fails. `src-tauri/src/settings_admin.rs:144+` only handles the main hotkey. If
phase 1 ships alone, an imported invalid `screen_hotkey` is saved but never used. The `settings_schema.rs:34`
doc comment names a default (`Ctrl+Alt+Shift+Space`) that is not defined anywhere yet. Phase 3 must close
both. Also, `save_command`'s collision check (`settings_admin.rs:87-91`) only compares against the main hotkey;
phase 3 should add the screen hotkey.

### LOW-6: nits
- `prompt_builder.rs:130`: `clean_label` was widened to `pub(crate)` but nothing outside the module uses it
  (`image_prompt_builder` only uses `push_language`). Revert it, per YAGNI.
- `sensitive_image.rs:180-184`: the "boundary" test only checks that `max_raw_bytes()` fits. Add
  `(max_raw_bytes() + 1).div_ceil(3) * 4 > MAX_UPLOAD_BASE64_BYTES` to pin the edge.
- `image_prompt_builder.rs:105-111`: the "never the app name" test is structural, since `build` takes no app
  input, so the plan's "even with share_app_name on" holds by signature. Fine. Phase 3 must not add the name
  on the shell side.

## Explicit checks

(a) Acceptance and tests from the phase file. Everything is present: sensitive_image Debug/`Some(&img)`/`vec![img]`
canary and base64 canary, `bytes=N`, data URL per media type, the 4 `fit_long_side` cases plus 0×0,
`max_raw_bytes`. Golden text bodies, both image shapes, follow-up turns staying plain strings, Anthropic
top-level `system`. All 7 `imageNotSupported` positives plus the 401/429/5 MB negatives, with existing cases
moved verbatim. Image prompt builder: rules, IMAGE_IS_DATA, `Task:` tail, language, no `<text-`, non-empty
user text, follow_up. State table: transitions, `explore(Selecting)`, the busy assertion. History: round trip,
old line reads false, no key on text entries. Settings: old file gives `None`, import copies the field, export
round-trip includes it. **Missing:** only the "golden first" commit (LOW-4) and the max+1 boundary half (LOW-6).

(b) Regressions. Text bodies are identical (LOW-4 reasoning). `push_language` produces exactly the old
inline output, and app-name order is unchanged (`prompt_builder.rs:47,58-60`). Classifier: one regression,
MEDIUM-1. I also checked "image content" and "content must be a string": text requests always send string
content and these phrases do not appear in ordinary text-path errors, so I found no other text-path flip.

(c) Public contract. Additive only: `ChatMessage.image` and `ChatMessage::text`, `HistoryEntry.screen_area`,
the `HttpErrorClass::ImageNotSupported` and `SessionState::Selecting` variants, and `Settings.screen_hotkey`.
New pub fields and variants would break struct literals and exhaustive matches outside the crate, but every
consumer is in this workspace and has been updated (`session_view.rs:162`). The persisted formats stay
compatible: neither `Stored` nor `Settings` uses `deny_unknown_fields`, `Settings` is `#[serde(default)]`,
and `screen_area` is skipped when false. UI types (`ipc.ts` state union, `error-text.ts`) are left to phase 4
as the plan says.

(d) Patterns. Comment density, naming and file sizes (185/137 lines) match the repo. The tests were moved
into `#[path]` `provider_error_tests.rs`, which follows the existing `provider_stream_tests.rs` convention. No
logging. Core still has no `windows`/`tauri` imports.

(e) Leaks. I found no Debug path that prints bytes. `ChatMessage` and `ChatRequest` use derived Debug, which
goes through `Arc<SensitiveImage>` to the custom redacted Debug. `HistoryEntry` Debug is custom and
non-exhaustive. `Session` does not hold the image yet (phase 3). `SensitiveImage` has no Display and no serde.
`ProviderError.detail` is `SensitiveText` and truncated, so an echoed base64 fragment would stay redacted.
Zeroization gaps are in LOW-3; the copies in the serialized request body are accepted and documented.

## Unresolved questions
1. Do we want the shell-side guard (downgrade `imageNotSupported` on requests without an image) on top of the
   reorder, or is the reorder enough?
2. Is there a real captured OpenAI or OpenRouter body for a *valid vision model rejecting a bad image*, to
   use as a LOW-1 negative test?

Status: DONE_WITH_CONCERNS
Summary: Phase 1 meets all the acceptance tests and keeps text bodies and prompts unchanged. One medium
regression: the `imageNotSupported` arm sits before `about_model`, so text sessions whose model id contains
"multimodal" now get it instead of `modelNotFound`.
Concerns/Blockers: Fix MEDIUM-1 by moving the image arm after `about_model` (every current test still passes)
and add a regression test. The rest is low-severity follow-up.
