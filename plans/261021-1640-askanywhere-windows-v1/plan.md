---
title: "AskAnywhere Windows v1"
description: "Tauri 2 + Rust core desktop app: select text anywhere → hotkey → AI popup → replace/insert/copy. Windows v1, spike-gated, red-team reviewed."
status: in-progress
priority: P1
branch: ""
tags: [tauri, rust, svelte, windows, desktop, llm]
blockedBy: []
blocks: []
created: "2026-10-21T09:47:57.086Z"
createdBy: "ck:plan"
source: skill
---

# AskAnywhere Windows v1

## Overview

Greenfield. Build Windows v1 of AskAnywhere per brainstorm report
`plans/reports/brainstorm-261021-1640-askanywhere-architecture-report.md` (rationale & risks).
Phase 2 = two timeboxed gates: **2a UI** (Tauri vs Slint) and **2b capture** (per-app support rulings). macOS = next plan; core stays portable via platform traits.

## Locked decisions

- Stack: Tauri 2, Rust core (cargo workspace), Svelte 5 + Vite + TS UI, pnpm.
- Default hotkey: `Ctrl+Alt+Space`.
- Capture: UIA first (skip-list for Chromium/Electron) → clipboard Ctrl+C fallback with deadline-bounded whitelist snapshot/restore.
- Paste: fresh snapshot → delayed-render clipboard write → verified foreground → single `SendInput` → restore after target read (≤3 s), only if clipboard unchanged.
- RAM: core process <50 MB hard; total incl. WebView2 measured, aim ≤100 MB; gate fails if >120 MB.
- Signed builds before public release; unsigned only for Beta-0 private beta. Signing vendor TBD — must be chosen before phase 8.
- Proprietary source (private repo); installers + `latest.json` published to a public `askanywhere-releases` repo.
- OS support: Windows 10 1809+ and Windows 11.
- Proxy: reqwest default (static system proxy + env); PAC/authenticated proxies out of v1.
- Capacity: one full-time developer, no hard deadline (~11 weeks calendar; Beta-0 ≈ week 6–7).
- Context to AI: app friendly name only, never window title/URL.
- v1 Replace keeps plain text (or sanitized rich for Word/Outlook); original paragraph formatting not preserved (documented).

## Repo layout (target)

```
/
├── Cargo.toml                     # workspace
├── crates/
│   ├── askanywhere-core/          # platform-agnostic: settings, app_rules, commands, prompt, providers, session, history, markdown, i18n strings
│   └── askanywhere-platform/      # traits/types + windows/ impl: capture orchestrator, UIA, clipboard, paste, input, caret, keyring, dpapi
├── src-tauri/                     # app shell: windows, hotkey_manager, tray, IPC (per-window capabilities), plugins
├── ui/                            # Svelte 5: popup/, settings/, onboarding/, history/, lib/ (i18n, ipc, markdown, provider-form)
├── tools/                         # perf/memory scripts, delayed-paste test target
└── docs/
```

## Phases

| Phase | Name | Depends on | Effort | Status |
|-------|------|-----------|--------|--------|
| 1 | [Foundation scaffold](./phase-01-foundation-scaffold.md) | — | 2d | Completed 2026-10-21 (releases repo deferred to before phase 7; CI pending first push) |
| 2 | [Spike gate: capture, paste, perf](./phase-02-spike-gate-capture-paste-perf.md) | 1 | 6d (2a 1.5d + 2b 4.5d) | Completed 2026-10-22 — 2a: continue with Tauri 2; 2b: all 8 apps support (terminals Copy-only) ([gate report](./reports/spike-gate-results-report.md)) |
| 3 | [Core loop](./phase-03-core-loop.md) | 2 (both gates pass) | 8d | Completed 2026-10-23 — live API (DeepSeek, OpenAI format) + GUI manual round PASS ([test report](./reports/phase-03-live-api-integration-test-report.md)) |
| 4 | [Providers and secrets](./phase-04-providers-and-secrets.md) | 3 | 5d | Completed 2026-10-23 — automated + live DeepSeek (both formats) + GUI manual round PASS ([test report](./reports/phase-04-provider-integration-test-report.md)) |
| 5 | [Commands and settings](./phase-05-commands-and-settings.md) — **Beta-0 cut** | 4 | 5d | Completed 2026-10-23 — automated + GUI round (incl. RAM check) PASS; Beta-0 tester distribution = owner action ([test report](./reports/phase-05-commands-settings-test-report.md), [Beta-0 checklist](./reports/beta-0-private-beta-checklist-report.md)) |
| 6 | [Context and per-app rules](./phase-06-context-and-per-app-rules.md) | 3, 5 | 6d | Completed 2026-10-23 — automated + GUI manual round PASS ([test report](./reports/phase-06-context-per-app-rules-test-report.md)) |
| 7 | [Product shell](./phase-07-product-shell.md) | 4, 5, 6 | 4d | Completed 2026-10-23 — automated + GUI round 13/13 PASS; updater + license list moved to phase 8 ([test report](./reports/phase-07-product-shell-test-report.md)) |
| 8 | [Hardening and release](./phase-08-hardening-and-release.md) | all | 9d | In progress — round 1 built (updater, uninstall cleanup, installer, WER opt-out, canary, licenses, release workflow, docs); signing vendor, releases repo, VM/perf matrix pending ([test report](./reports/phase-08-hardening-release-test-report.md)) |

Total ≈ 46 dev-days + 20% buffer ≈ **55 dev-days** (single dev, strictly sequential). If gate 2a says "swap UI to Slint" → re-plan phases 3–7 before continuing.

## Acceptance criteria (v1 done)

- [ ] Word: select paragraph → hotkey → "Fix spelling & grammar" → Replace → corrected in place; prior clipboard byte-identical (whitelisted formats).
- [ ] Same flow green (or ruled "degrade" in gate report and accepted) in Word, Excel (cell edit), Outlook, Notepad, Chrome input, Zalo, Telegram, VS Code (`docs/app-compatibility-matrix.md`).
- [ ] Hotkey→popup visible p95 <200 ms; installer <15 MB; core RAM <50 MB; idle CPU ~0; startup <1 s.
- [ ] Whole main flow keyboard-only.
- [ ] Fresh Windows VM with an existing API key: install → first successful Replace in Notepad <2 min.
- [ ] Zero user text / key fragments in logs, settings, exports, WebView2 data, crash-dump dirs (automated canary).
- [ ] Signed installer + signed updater manifest published; uninstall removes data + keys.

## Cross-cutting invariants (all phases)

- User text in `SensitiveText`, keys in `secrecy::SecretString`; Debug/Display redact. Never log raw; reqwest errors logged `without_url()`.
- Network: only user-configured provider (on explicit action) and update manifest. Redirects disabled; `http://` loopback only; keys bound to provider origin.
- Platform code only in `askanywhere-platform`; core never imports `windows`.
- IPC: every app command listed in `AppManifest`; each window gets its own capability file; popup cannot reach settings/secrets commands.
- LLM output untrusted: strict DOMPurify allowlist in UI; sanitized allowlist for rich paste; navigation locked in all windows; per-request nonce delimiter around user text.
- Every `extern "system"` callback wrapped in `ffi_guard!`; `parking_lot` locks; session task supervised.
- Clipboard: never overwrite user clipboard without a fresh restorable snapshot; on any verification failure leave clipboard untouched and keep result in popup.
- All mutations of settings through single writer; durable atomic writes.

## Dependencies

None (no other unfinished plans). macOS plan will be `blockedBy` this one.

## Open questions

- Signing vendor (OV + cloud signing vs Azure Artifact Signing eligibility in Vietnam vs EV) — decide before phase 8; blocks public release only.
- If Word, Chrome or Notepad fail gate 2b → stop or redesign (needs user call at that time).
- Public `askanywhere-releases` repo: deferred by user (2026-10-21) — create before phase 7 (updater endpoint).

## Red Team Review

### Session — 2026-10-21
**Findings:** 15 merged from 40 raw (15 accepted — 3 partially; 0 rejected)
**Severity breakdown:** 6 Critical, 8 High, 1 Medium
**Reviewer reports:** `reports/from-code-reviewer-to-planner-red-team-{security-adversary,failure-mode-analyst,assumption-destroyer,scope-complexity-critic}-plan-review-report.md`

| # | Finding | Severity | Disposition | Applied To |
|---|---------|----------|-------------|------------|
| 1 | Clipboard restore races / stale snapshot / verify-fail overwrite / snapshot hang | Critical | Accept (partial: no on-disk journal; quit/update wait idle instead) | Phase 2, 7, plan |
| 2 | Unverified popup activation, held keys, check-then-act, HWND reuse, wrong conversation | Critical | Accept | Phase 2, 3, 8 |
| 3 | Key exfiltration via base_url/import/redirect/http | Critical | Accept | Phase 3, 4, 5 |
| 4 | IPC not scoped per window; permissive sanitizer; navigation | Critical | Accept | Phase 1, 3, 4 |
| 5 | Overloaded spike, no app-failure rule, no beta cut, no buffer, gold plating | Critical | Accept | Phase 2, 5, 6, 8, plan |
| 6 | Settings/i18n/provider-form/contracts used before built; false 6∥7 overlap; write durability | Critical | Accept | Phase 2–7, plan |
| 7 | UIA worker hang, stale results, Chromium/VS Code side effects, Empty semantics | High | Accept | Phase 2 |
| 8 | Incomplete session state machine, no session ids, split hotkey ownership, digit keys | High | Accept | Phase 2, 3, 5, 6, 7 |
| 9 | Panic boundary misses FFI callbacks, poisoning, WebView2 crash, lifecycle | High | Accept | Phase 1, 3, 8 |
| 10 | Terminal/chat/unknown-app paste hazards, Excel modes, Word objects | High | Accept (partial: original-formatting preservation deferred) | Phase 3, 6 |
| 11 | Unsanitized rich paste; prompt delimiter injection | High | Accept | Phase 3, 6 |
| 12 | Source Ctrl+C leaks to Win+V/cloud; password fields | High | Accept (revised 2026-10-23 by user: no disclosure prompt, the hotkey press authorizes Ctrl+C; opt-in "UI Automation only") | Phase 2, 6 |
| 13 | Provider adapter errors (max_tokens, reasoning models, Gemini blocks), keyring feature/roaming, trait→enum | High | Accept | Phase 3, 4 |
| 14 | Updater key/CI supply chain, DLL sideload, bootstrapper, install path | High | Accept | Phase 1, 7, 8 |
| 15 | Crash dumps, URL-in-errors, canary scope, history plaintext/roaming, uninstall cleanup | Medium | Accept | Phase 1, 7, 8 |

### Whole-Plan Consistency Sweep
- Files reread: plan.md, phase-01 … phase-08 (all rewritten this session)
- Decision deltas checked: 14 (settings store→P3, i18n→P3, app-rule presets→P3, hotkey_manager→P2, provider enum, provider-form shared, P7 depends on P6, Beta-0 at P5, migrations/ArcSwap/UWP/Win+V-delete/EMF/TrySuspend removed, Alt+1..9 keymap, paths via Tauri dirs, delayed-render paste, embedBootstrapper, onboarding criterion restated)
- Reconciled stale references: 0 remaining (grep for ArcSwap, migrations, spike_flow, UWP, TrySuspend, EMF, Win+V delete, fixed 300 ms restore, %APPDATA%/%LOCALAPPDATA% hardcodes, downloadBootstrapper, ChatProvider/secrets_store traits, pause_state, bare 1–9 keymap, "disjoint files" → only intentional "removed/dropped" notes remain)
- Note: brainstorm report is a historical artifact; where it differs (e.g., fixed restore delay, single UIA→clipboard flow), this plan supersedes it.
- Unresolved contradictions: 0

## Validation Log

### Session 1 — 2026-10-21
**Trigger:** `/ck:plan validate` after red-team review
**Questions asked:** 4 (verification pass skipped: Red Team Review already fact-checked; no `[UNVERIFIED]` tags)

#### Questions & Answers

1. **[Architecture]** Release hosting & license: the updater (phase 7) needs latest.json + installers at a public URL. Which model?
   - Options: Open source, public repo | Proprietary + public releases repo | Proprietary + static host
   - **Answer:** Proprietary + public releases repo
   - **Rationale:** private repo release assets need auth, so updater endpoint must live in a public releases-only repo; adds license policy (no GPL deps) and cross-repo publish token.
2. **[Risks]** Code signing route for public release?
   - Options: OV cert with cloud signing | Certum Open Source cert | Azure Artifact Signing | Decide later
   - **Answer:** Decide later
   - **Rationale:** Beta-0 unaffected; public release gated in phase 8 on vendor chosen + cert issued.
3. **[Scope]** Minimum supported Windows version?
   - Options: Win10 22H2 + Win11 | Windows 11 only | Win10 1809+ and Win11
   - **Answer:** Win10 1809+ and Win11
   - **Rationale:** widest reach; 1809 often lacks WebView2 runtime (installer needs internet) and has older UIA/clipboard behavior → extra test pass (+1d phase 8).
4. **[Assumptions]** Developer capacity & deadline?
   - Options: Full-time, no hard deadline | Part-time, no hard deadline | Fixed deadline, cut scope
   - **Answer:** Full-time, no hard deadline
   - **Rationale:** full v1 scope kept; ~11 weeks calendar.

Resolved without asking: corporate proxy → reqwest default (static system proxy + env), verify in phase 4; PAC/auth proxies out of v1.

#### Confirmed Decisions
- Hosting: private source + public `askanywhere-releases` repo — updater needs public URL.
- Signing: deferred; hard gate before public release.
- OS floor: Windows 10 1809 (17763) + Windows 11.
- Capacity: 1 full-time dev, no deadline.

#### Action Items
- [ ] Phase 1: LICENSE (proprietary), `deny.toml` license policy, create public releases repo.
- [ ] Phase 8: publish to releases repo with scoped token; installer OS-version check; 1809 + 22H2 passes; signing gate.
- [ ] Before phase 8: choose signing vendor.

#### Impact on Phases
- Phase 1: steps 10–11 (proprietary setup, signing deferred).
- Phase 4: proxy risk resolved.
- Phase 7: updater endpoint on releases repo.
- Phase 8: release CI target, OS floor, Win10 1809 pass, perf VM, signing gate, effort 8d → 9d.

### Whole-Plan Consistency Sweep
- Files reread: plan.md, phase-01 … phase-08
- Decision deltas checked: 5 (releases repo, signing deferred, OS floor 1809, proxy scope, effort 8→9d / total 55d)
- Reconciled stale references: 0 remaining (scan: old Win10 22H2-only floor, signing procurement wording, generic GitHub Releases endpoint, 54/45-day totals, proxy/license open questions)
- Unresolved contradictions: 0

