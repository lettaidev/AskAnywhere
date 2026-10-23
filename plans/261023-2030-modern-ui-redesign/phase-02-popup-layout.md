# Phase 2 — Popup layout

## Files
`ui/src/popup/*.svelte` (popup-app, selection-preview → header context, prompt-input, command-list → chip row, response-view, result-actions → footer, click-to-focus-hint).

## Rules
- Keymap (`lib/popup-keymap.ts`) untouched; `data-command-list` kept; ARIA roles/labels kept.
- Drag handle via `data-tauri-drag-region`; close button → `session.close()`.
- Empty state when no answer; typing dots while streaming.
- No new clipboard paths.
