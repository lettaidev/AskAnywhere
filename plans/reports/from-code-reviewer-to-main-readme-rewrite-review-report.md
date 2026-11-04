# README rewrite fact-check

Scope: `README.md` (working copy, 291 lines) vs `git show HEAD:README.md` (145 lines). Static check against code; no files edited. Links checked with `test -e`.

Verdict: accurate overall. No Critical/High. 3 Medium, 7 Low. All relative links resolve.

## Medium

**M1. The Enter row hides that the answer to a typed question replaces the selection.** README:62 / VI:157 say Enter runs "the command's default action (Translate and Rewrite: Replace)".
- A free prompt's default is Replace: `src-tauri/src/session_store/runs.rs:98-102` (text), `:82-84` (screen area, which falls back to Copy).
- Ask/Explain/Summarize are `DefaultAction::View`, so Enter copies: `crates/askanywhere-core/src/builtin_commands.rs:70,79,87`, `session_view.rs:144-148`.
- Effect: someone who selects text, types "what does this mean?" and presses Enter has the selection overwritten. The README never warns about this.
- Fix: "after an answer: Translate, Rewrite and typed questions Replace; Ask, Explain, Summarize Copy (set per command in Settings → Commands); a follow-up if you typed one; after an error, Retry". Mirror it in VI.

**M2. The VI section leaves out points that appear only in the EN Features list** (README:15-24 vs VI:117-120). The VI guide has none of these:
- "Terminals are Copy only" for text commands. VI:173 mentions terminals for screen-area Insert only. Behavior: `session_store.rs:121-125` (`rule.copy_only()`).
- The list of apps that work, with the [app compatibility matrix] link.
- The built-in command names Ask/Explain/Summarize (VI names only Dịch, Viết lại).
- The "English and Vietnamese UI" note.
- The pre-alpha status line.
- Fix: add a short VI "Tính năng" block, or at least the terminal Copy-only rule and the matrix link. This is needed for the user decision that VI says the same things as EN.

**M3. "Node 24 and pnpm 11 (pinned in `package.json`)" (README:230) is half wrong.** `package.json:4` pins only `pnpm@11.9.0`. It has no `engines` field, and there is no `.nvmrc` or `.node-version`. Node 24 is pinned only in `.github/workflows/ci.yml:30`. Fix: "pnpm 11 (pinned in `package.json`); Node 24 (as in CI)".

## Low

- **L1. The "Checks (same as CI)" list (README:242-252) is not quite CI.**
  - It leaves out the core-stays-platform-agnostic `cargo tree` check (`ci.yml:64-72`).
  - CI installs with `--ignore-scripts` (`ci.yml:41`); README:238 does not. That is fine for `tauri dev`, but the heading overstates parity.
  - Fix: add the cargo-tree check, or change the heading to "main CI checks".
- **L2. "Tray app: pause hotkeys, history, signed updates, first-run guide" (README:24) suggests the tray can open the first-run guide.** It cannot. The guide opens only at startup when wanted (`src-tauri/src/lib.rs:299-300`), and the tray menu has no item for it (`tray_menu.rs:140-158`).
- **L3. The old qualifier "with several models" was dropped** (old README:38, new :82 / VI:177). The model menu shows only when `choices.length > 1` (`popup-app.svelte`, ModelPicker branch). A single-model user is told to "pick a vision model in the model menu", which does not exist for them. Fix: "add a vision model in Settings → AI, pick it in the model menu and Retry".
- **L4. Enter after an error with text typed sends a follow-up, not Retry.** `ui/src/lib/popup-keymap.ts:65-66` checks `followUp` before `failed`. The backend refuses it when no partial answer exists (`runs.rs:108-111`). This is an edge case; at most add "(nothing typed)".
- **L5. Blocked apps (password managers, the user's blocklist) refuse a screen capture completely** (`screen_capture_flow.rs:132-137`). The screen-area bullets (README:78-80) list only the Insert limits. Optional one-liner.
- **L6. VI:193 "giao diện" for theme is ambiguous** (it reads as "interface"). vi.json `general.theme` = "Giao diện sáng/tối". Fix: use "giao diện sáng/tối".
- **L7. The `tools/` line (README:221) omits the test helpers** `privacy-canary-scan.ps1` and `delayed-paste-test-target.ps1`. Nit: "measurement, test, signing, release and license scripts".

## Verified OK (evidence)

- **Hotkeys:** Ctrl+Alt+Space and Ctrl+Alt+S (`hotkey_manager.rs:34-44`, `hotkey_text.rs:99-101`). The AltGr/Polish note is in `hotkey_manager.rs:39-41`.
- **Popup key table:** matches `popup-keymap.ts:5-18,49-77` (digits only in the list, Shift+Enter new line, Ctrl+Enter, Ctrl+Shift+C, Ctrl+R, Ctrl+, , Esc stop/close).
- **Popup controls:** Quit sits next to Settings in the footer (`popup-app.svelte:348-360`). The header button for a new screen area keeps the target app (`screen_capture_flow.rs:43,126`).
- **Tray:**
  - Left click opens Settings (`tray_menu.rs:71-78`).
  - Item order matches: Capture, Settings, Pause/Resume, History, About, Quit; "Install update … and restart" is added at the top when an update exists (`:140-158`).
  - EN/VI labels match `tray.*` in en.json/vi.json.
- **Screen area:**
  - No Replace, and Enter copies (`session_view.rs:131-148`).
  - Insert is off for elevated apps, password fields and copy-only apps (`session_store.rs:121-125`).
  - A popup opened from the tray has no target, so Copy only (`screen_capture_flow.rs:41,125`).
  - Esc or right-click cancels (`screen_region_overlay.rs:5`, `_wndproc.rs:111`).
  - The image is never stored, history keeps only a marker (`history_store.rs:54`).
  - Vision error text EN/VI matches `error.imageNotSupported` (prefix).
- **Settings tabs:** contents match the `*-tab.svelte` files and their children (HotkeyRecorder, ProvidersSection with Test connection, ThirdPartyNotices). The VI tab names match `tabs.*` (Chung/AI/Lệnh/Ứng dụng/Quyền riêng tư/Nâng cao/Giới thiệu).
- **"API keys are not exported":** `settings_import_export.rs:1` and `advanced.backupHint`.
- **API key optional:** an empty key means Keep/no key (`provider-form.svelte:93-94`, `provider_admin.rs:36-43`).
- **Install:**
  - Windows 1809 minimum: `nsis-hooks.nsh:5-12`.
  - No admin rights: `tauri.conf.json` `installMode: currentUser`.
  - Installer name matches `productName` AskAnywhere.
- **Uninstall:**
  - The "Delete the application data" checkbox, with key cleanup, is in `nsis-hooks.nsh:15-25`.
  - No NSIS `languages` are configured, so the English label in VI is correct.
  - The label string itself comes from Tauri's NSIS template; it is not in the repo, so I could not verify it locally.
- **Logs:**
  - Path is `app_log_dir()` (`lib.rs:240`) with identifier `com.askanywhere.app`, giving `%LOCALAPPDATA%\com.askanywhere.app\logs`.
  - Rotation is 5 × 1 MB (`logging.rs:1,18-20`).
- **Developer section:**
  - Toolchain is pinned in `rust-toolchain.toml` (1.94.1).
  - The check commands match `ci.yml:44-60`, with `--locked`.
  - `cargo deny check` matches `ci.yml:100-102`.
  - The live test command and the `ASKANYWHERE_LIVE_*` variables match `live_provider_test.rs:1-14`.
  - Build output `target/release/bundle/nsis/` matches `ci.yml:82`.
  - `tools/third-party-notices.mjs` exists.
- **Content carried over from the old README:** the Quit button, model-pick memory, Polish/JetBrains note, tray tip, uninstall text, LNK1104 fix, logs line and license/releases repo are all kept. The new version adds `pnpm audit --prod`, `--locked` and the tray Settings item, which were missing before and are correct.
- **Links:** all 8 targets exist (7 docs + LICENSE).

## Unresolved questions

- Is Replace as the default for a free prompt intended? It shows only in `runs.rs`, and no test or doc covers it. If it is a bug, fix the code rather than documenting it.
