# Brainstorm: data AskAnywhere sends to AI providers

Date: 2026-10-27 · Mode: explanation only (no change decided)

## Question

What kinds of input go in the POST body to OpenAI-/Anthropic-compatible servers?

## Today (source: `crates/askanywhere-core/src/providers/*_protocol.rs`, `prompt_builder.rs`, `sensitive_image.rs`)

- One POST per request, JSON body, to the endpoint URL as typed. Non-streamed only for Test
  connection (16-token ping).
- **Text, always.** System prompt = rules + command instruction (never user text). User's
  selection/question in a `user` turn; follow-ups add `assistant`/`user` turns.
- **One image, screen-area capture only.** PNG or JPEG, long side ≤ 1568 px, base64 ≤ 5 MB,
  first user turn only. Never saved.
- No files, PDFs, audio, tools.

| | OpenAI-compatible | Anthropic-compatible |
|---|---|---|
| Body | `model`, `stream`, `messages` | `model`, `max_tokens`, `stream`, `messages`, `system` |
| System prompt | first message `role: "system"` | top-level `system` |
| Text turn | `content`: string | `content`: string |
| Image turn | `[{type:"text"}, {type:"image_url", image_url:{url:"data:image/…;base64,…"}}]` | `[{type:"image", source:{type:"base64", media_type, data}}, {type:"text"}]` |
| Auth | `Authorization: Bearer <key>` | `x-api-key` + `anthropic-version: 2023-06-01` |

## What the formats could also carry (from API knowledge, not re-checked against current docs)

- Anthropic: GIF/WebP images, image URLs, `document` blocks (PDF, plain text), tool use.
- OpenAI: `input_audio` parts, `file` parts (PDF), newer models only.
- "Compatible" servers often support text only, sometimes images; with hand-entered endpoints
  the app can't know capabilities; unsupported parts fail as HTTP 400.

## Options noted (not chosen)

1. More image sources (clipboard, file, several images), same wire shape. Lowest risk.
2. Files read locally and sent as text. Works everywhere; PDF parser = new dependency.
3. Native document/audio parts. Official recent models only; per-format code.

## Decision

User wanted the explanation only. No plan.

## Is it OK? (follow-up check, 2026-10-27)

Verdict: yes, bodies are valid for both formats. Checked:
- Anthropic: `max_tokens` sent (required), top-level `system`, image block before text
  (recommended order), PNG/JPEG, long side 1568 px, base64 <= 5 MB (inside per-image limit),
  `x-api-key` + `anthropic-version: 2023-06-01` (still accepted; newer `2026-10-21` exists,
  switch is safe here since no `temperature`/`top_p`/`top_k`/documents are sent; not needed).
- Turns: start with user, alternate user/assistant/user; empty answer or empty follow-up
  refused before sending (`session_store/runs.rs`), so no empty content blocks.
- OpenAI: no optional params, `system` role, data-URL image. Fine for compatible servers.
- Test connection (16 tokens): a cut-off reply still counts as success (`parse_reply` -> Ok),
  so always-thinking models pass.

One weak spot: default `max_tokens` 4096 (Anthropic format). Current Claude models always
think (Opus 5.5 can't disable it) and thinking counts against `max_tokens` -> long answers may
end "cut off". User can raise it in Advanced; a higher default (~16000) for new providers
would help. Not changed.

## Unresolved questions

- None.
