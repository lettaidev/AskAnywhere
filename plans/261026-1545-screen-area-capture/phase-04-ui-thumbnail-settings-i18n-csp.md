# Phase 4 — UI: thumbnail, actions, settings hotkey, i18n, CSP

Folders: `ui/`, `src-tauri/tauri.conf.json`. Contract from phase 3 (IPC additive, no new
command). Context: `docs/code-standards.md` (UI look, CSP, no inline styles), existing
`selection-preview.svelte`, `hotkey-recorder.svelte`.

## Requirements
- Popup opens with a small thumbnail where the selection preview is; header stays a drag area.
- Commands + free prompt enabled for screen sessions; Replace never shown; Insert + Copy shown
  per `pasteAllowed`; "Copy only" note also for screen sessions.
- `imageNotSupported` → "This model can't read images — pick another model" (+ Settings link
  as for setup errors, so single-model users can add one).
- Settings → General: second hotkey row "Screen area hotkey" with the same recorder.
- History: entries show a "Screen area" marker.
- CSP: `img-src 'self' data:` in both `csp` and `devCsp` — nothing else widened.
- en + vi for every new string (i18n parity test).

## Files
| Action | File | What |
|---|---|---|
| modify | `ui/src/lib/ipc.ts:37-60` | `SessionView`: `capture` + `"screen"`, `state` + `"selecting"`, `image: string \| null` |
| modify | `ui/src/lib/settings-client.ts:65-75,103` | `GeneralView` screen fields; `hotkeySet(hotkey, slot: "main" \| "screen" = "main")` |
| modify | `ui/src/popup/popup-session.svelte.ts:47-68,142-146` | default view `image: null`; `runCommand` allowed with `selection \|\| image` |
| modify | `ui/src/popup/result-state.ts` | `hasInput(view)` (selection or image) — shared by session + app |
| modify | `ui/src/popup/popup-app.svelte:33-38,267` | placeholder `prompt.askScreen`; `CommandList enabled={hasInput(view)}` |
| modify | `ui/src/popup/selection-preview.svelte:13-33` | `{#if view.image}` `<img>` thumbnail; copy-only note for `screen` |
| modify | `ui/src/popup/capture-status.ts:6-17` | case `"screen"`, `"selecting"` not needed (popup hidden) |
| modify | `ui/src/popup/result-actions.svelte:58-74` | Replace button only when `view.capture !== "screen"` |
| modify | `ui/src/popup/result-hints.svelte` | no Replace hints for a screen area (`replaceBlocked: "screenArea"`); Insert hints stay |
| modify | `ui/src/lib/error-text.ts:10-18` | `offersSetup(error, models)`: setup errors, and `imageNotSupported` only with one model set up (with several, the popup's picker + Retry keep the area; Settings would close the popup) — user decision |
| modify | `ui/src/settings/hotkey-recorder.svelte:11-38` | prop `slot` passed to `hotkeySet` |
| modify | `ui/src/settings/general-tab.svelte:42-75` | screen hotkey section (same paused/inactive notes) |
| modify | `ui/src/history/history-client.ts`, `history-entry.svelte:52`, `history-app.svelte` | `screenArea` marker (tag) in list + entry |
| modify | `ui/src/lib/i18n/en.json`, `vi.json` | keys below |
| modify | `src-tauri/tauri.conf.json` `app.security.csp/devCsp` `img-src` | `"'self' data:"` |
| modify | `ui/vite.config.ts:32` | comment: assets still never inlined; `data:` in `img-src` is for the screen thumbnail only |
| modify | `ui/src/popup/popup-session.test.ts` | screen cases |

## Steps
1. Types first (`ipc.ts`, `settings-client.ts`, history client); `pnpm -C ui check` shows every use.
2. `result-state.ts`: `export const hasInput = (v) => !!v?.selection || !!v?.image;` use in
   `popup-session.svelte.ts:144` and `popup-app.svelte:267` (DRY).
3. Thumbnail in `selection-preview.svelte`: `<img class="thumb" src={view.image} alt={t("capture.screen")} draggable="false">`
   + `<span class="clip">{t("capture.screen")}</span>`; CSS in the component's `<style>` (no
   inline style): `max-height: 40px; max-width: 120px; object-fit: contain; border-radius:
   var(--radius-s, 4px); border: 1px solid var(--border-soft); pointer-events: none` (keeps the
   header draggable; tokens from `theme.css`, no hard-coded colors).
4. `result-actions.svelte`: wrap the Replace `{@render}` in `{#if view.capture !== "screen"}`;
   Insert keeps `Ctrl ↵`; Enter default comes from `view.defaultAction` (Rust: copy for screen).
5. Settings: `HotkeyRecorder slot="screen" hotkey={view.screenHotkey} defaultHotkey={view.screenHotkeyDefault}`;
   saved notice `general.screenHotkeySaved`; inactive `general.screenHotkeyInactive`; paused note reused.
6. History marker: small tag `history.screenArea` where the input preview would be.
7. CSP both blocks: `"img-src": "'self' data:"`. Verify with `pnpm tauri build` (release CSP is
   injected only there) — thumbnail visible, console has no CSP violation.

## i18n keys (en / vi)
| Key | en | vi |
|---|---|---|
| `tray.captureScreen` | Capture screen area | Chụp vùng màn hình |
| `capture.screen` | Screen area | Vùng màn hình |
| `prompt.askScreen` | Ask about this screen area… | Hỏi về vùng màn hình này… |
| `unsupported.screenUnavailable` | Couldn't capture the screen. | Không chụp được màn hình. |
| `error.imageNotSupported` | This model can't read images — pick another model. | Model này không đọc được hình ảnh — hãy chọn model khác. |
| `refused.replaceNotForScreen` | Replace isn't available for a screen area: use Insert or Copy. | Không thể Thay thế với vùng màn hình: hãy dùng Chèn hoặc Sao chép. |
| `general.screenHotkey` | Screen area hotkey | Phím tắt chụp vùng màn hình |
| `general.screenHotkeyHint` | Drag over any part of the screen, then ask about it. | Kéo chọn một vùng trên màn hình rồi hỏi về nó. |
| `general.screenHotkeySaved` | Screen area hotkey changed to {hotkey}. | Đã đổi phím tắt chụp vùng thành {hotkey}. |
| `general.screenHotkeyInactive` | This hotkey doesn't work right now: another app or one of your AskAnywhere hotkeys uses it. Choose another one. | Phím tắt này đang không hoạt động: ứng dụng khác hoặc một phím tắt AskAnywhere khác đang dùng. Hãy chọn phím khác. |
| `history.screenArea` | Screen area | Vùng màn hình |
`settings.error.hotkeyTaken` text: extend to "(main hotkey, screen area hotkey or another command)".

## Tests
- `pnpm -C ui check` 0/0; `pnpm -C ui test`: i18n parity (existing test), `popup-session.test.ts`:
  `runCommand` calls IPC when `image` set and `selection` null; `hasInput` cases; capture status `"screen"`.
- Manual (dev + release build): thumbnail shown, drag from header still works, Replace absent,
  Insert/Copy shortcuts, Settings screen hotkey record/type/reset, history marker.

## Risks / rollback
| Risk | L×I | Mitigation |
|---|---|---|
| CSP widened more than needed | L×M | only `img-src` gets `data:`; answers never render `<img>` (sanitizer drops images, `markdown-renderer.ts:4`) |
| Thumbnail breaks header drag | M×L | `pointer-events: none`, `draggable="false"` |
| Dev CSP differs from release | M×L | `devCsp` changed in the same edit; release build check |
Rollback: revert phase commit; Rust fields are additive (UI ignoring them is harmless).
