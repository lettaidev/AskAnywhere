---
phase: 6
title: "Context and per-app rules"
status: in-progress
priority: P2
effort: "6d"
dependencies: [3, 5]
---

# Phase 6: Context and per-app rules

## Overview
App friendly name in AI context, user overrides on top of phase 3 app-rule presets, Per-app + Privacy settings tabs, sanitized rich paste for Word/Outlook, Excel mode handling, Word object guard, per-command hotkeys, elevated-app notice, clipboard-history disclosure.

## Requirements
- Functional:
  - AI context line "User is working in {friendly name}" (toggle, default on). Never window title / URL.
  - User overrides of `AppRule` fields (risk class, pinned commands, paste format, newline key, capture strategy, blocked); presets extended: Outlook → "Draft email reply" pinned + rich; Word → rich; VS Code → Explain/Fix pinned.
  - Blocklist: add via running-app picker; enforcement stays on every entry path (phase 3).
  - **Rich paste sanitized** [RT-11]: markdown → HTML with raw HTML events dropped; allowlist p, br, strong, em, u, code, pre, ul, ol, li, blockquote, h1–h4, a; no images; `a` kept only if its URL appeared verbatim in the user's input, else rendered as plain text.
  - **Excel** [RT-10]: detect edit vs ready mode via UIA focused element; ready mode → multi-line results flattened or Replace blocked with notice; Insert below only in edit mode.
  - **Word objects** [RT-10]: selection containing U+FFFC → Replace refused with notice (Insert/Copy allowed); trailing paragraph mark normalized to match selection. Original paragraph formatting is **not** preserved in v1 (documented).
  - Per-command hotkeys via `hotkey_manager` (Pressed-only, pause-aware, blocklist-checked); open popup straight into streaming; Enter still required to apply.
  - Elevated target (we're not elevated) → notice, no capture/paste; re-checked at paste.
  - **Clipboard history** [RT-12]: no disclosure or prompt (revised 2026-10-23, see Decisions); UIA first, Ctrl+C fallback with the existing snapshot/restore safeguards; Privacy-tab option "UIA only (more private, fewer apps work)". Windows clipboard history / cloud settings are never changed.
- Non-functional: rule resolution O(1) by lowercase exe name.

## Architecture
- Friendly name: extend `target_window.rs` (version-info `FileDescription`, cached per exe path). No UWP resolution (no target app needs it). [RT-5][RT-6]
- `app_rule_resolver` merges presets ← user overrides (schema field `app_rule_overrides` added to settings schema).
- CF_HTML builder: header offsets `StartHTML/EndHTML/StartFragment/EndFragment` (UTF-8 bytes) + `CF_UNICODETEXT` in same delayed-render write.

## Related Code Files
- Modify: `crates/askanywhere-core/src/app_rules/{app_rule_schema.rs,builtin_app_presets.rs,app_rule_resolver.rs}`
- Modify: `crates/askanywhere-core/src/settings/settings_schema.rs`, `crates/askanywhere-core/src/command_catalog.rs` (per-command hotkey field), `crates/askanywhere-core/src/{session.rs,prompt_builder.rs}`
- Create: `crates/askanywhere-core/src/markdown_to_sanitized_cf_html.rs`
- Modify: `crates/askanywhere-platform/src/target_window.rs` (friendly name), `crates/askanywhere-platform/src/windows/{capture_orchestrator.rs,clipboard_paste.rs,uia_capture.rs}` (Excel mode, U+FFFC, rich payload)
- Create: `crates/askanywhere-platform/src/windows/running_apps.rs`
- Modify: `src-tauri/src/hotkey_manager.rs`, `src-tauri/src/ipc/settings_commands.rs`, `src-tauri/build.rs`
- Create: `ui/src/settings/{per-app-tab.svelte,app-rule-editor.svelte,privacy-tab.svelte,running-app-picker.svelte}`
- Modify: `ui/src/settings/{settings-app.svelte,command-editor.svelte}`, `ui/src/popup/command-list.svelte` (pinned display, stable numbers), `ui/src/lib/i18n/{vi,en}.json`

## Implementation Steps
1. Friendly name + elevation re-check at paste.
2. Override schema + resolver tests (precedence, unknown app defaults).
3. Wire overrides into capture, paste, popup order, prompt context.
4. Sanitized CF_HTML builder + tests (offsets; `<img>`, raw `<a>`, hidden span, link not in input → text).
5. Excel mode detection + ready-mode rules; U+FFFC guard + paragraph mark normalization.
6. Per-command hotkeys + editor field + conflict check.
7. UIA-only option (no clipboard-history detection or disclosure).
8. Per-app + Privacy tabs; running-app picker.
9. Update compat matrix.

## Decisions (2026-10-22, user)
- Clipboard history / cloud sync: **no prompt** (revised 2026-10-23; replaces "ask first").
  Pressing the hotkey authorizes capture: UIA first, Ctrl+C fallback when UIA cannot read the
  selection, no consent dialog or warning. Clipboard snapshot/restore and safety checks
  unchanged; Windows clipboard history / cloud settings never read for this or changed.
  "UI Automation only" stays an opt-in in Privacy.
- Excel ready mode + multi-line/tab answer → Replace refused (Copy only + notice); single-line
  answers still replace the cell; Insert below off in ready mode.
- Already in place: elevated target refused at capture and at paste (same process instance ⇒
  same integrity level); notice exists.
- Popup: pinned commands first, numbers stay global (Alt+N), per phase 5.
- Rich paste only for generated answers in apps whose rule says rich (Word, Outlook classic,
  new Outlook); rewrites paste exactly as written.

## Build slices
- **A core** — `AppRuleOverride` (all fields optional) in `Settings.app_rules` keyed by
  lowercase exe; presets in a lowercase map; `resolve(exe, terminal_window, overrides)`;
  `PasteFormat` + pinned commands; Outlook/Word/VS Code presets; `rich_paste` sanitized
  Markdown→HTML (allowlist, raw HTML/images dropped, links only if verbatim in input);
  prompt context "User is working in {name}"; per-command `hotkey`; privacy setting
  `capture_uia_only`.
- **B platform** — friendly name from version info (cached per path); `running_apps`;
  UIA focus kind (grid cell vs text edit) for Excel ready mode; U+FFFC detection on the
  selection.
- **C paste rules** — rich payload; object guard; paragraph-mark normalization; Excel ready
  mode rules.
- **D per-command hotkeys** — registration/swap in `hotkey_manager`, conflict check, capture →
  run at once.
- **E UI** — Per-app tab (+ editor, running-app picker), Privacy tab, popup pinned display,
  command editor hotkey field.
- **F verify** — tests, review, compat matrix, release build.

Status 2026-10-23: slices A–F built; review 1 High + 5 Medium + 7 Low fixed
([test report](./reports/phase-06-context-per-app-rules-test-report.md)); GUI round pending.
2026-10-23: clipboard-history consent removed per revised decision (popup question, Privacy
"Ask me again", `clipboard_history_ack`, registry detection).

## Success Criteria
- [ ] Outlook: "Draft email reply" first; reply keeps bold/lists; injected `<img>`/foreign links never reach Outlook.
- [ ] Zalo/Telegram Insert never sends; Excel edit mode stays in cell; Excel ready mode never overwrites neighbor cells.
- [ ] Word selection with embedded object → Replace refused with notice.
- [ ] Per-command Translate hotkey streams immediately; paused app ignores it.
- [ ] Elevated Notepad → notice, no keystrokes.
- [ ] Prompt contains friendly name only (test).

## Risk Assessment
- Rich editors (Gmail, Zalo) picking CF_HTML → rich only via rule, default plain.
- Exe names vary by install channel → presets match multiple names.
