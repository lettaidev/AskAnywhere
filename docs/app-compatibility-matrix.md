# App Compatibility Matrix

Filled during gate 2b (Windows 11) and phase 8 (Windows 10 1809 / 22H2 passes).
Ruling per app: **support** · **degrade** (documented limitation, accepted) · **unsupported**.

Legend: ✅ works · ⚠️ works with caveat · ❌ fails · — not tested.

Capture method: UI Automation unless the app is skip-listed (Chromium/Electron/Qt chat apps,
VS Code, new Outlook → clipboard, Ctrl+C). Terminals (Windows Terminal, classic console): UIA,
else clipboard with Ctrl+Shift+C; results are **Copy-only** there (Enter or a multi-line
paste would run commands).
Insert below: Right → new line → paste; new line = Alt+Enter in Excel, Shift+Enter in Zalo
and Telegram, Enter elsewhere (in web chat apps such as Slack/Teams/WhatsApp in a browser,
Enter sends the message: record per app).

Gate 2b run (2026-10-22): capture method column = designed path (UIA may fall back to the
clipboard); per-app log timings were not recorded.

| App (exe) | Capture method | Plain text | HTML/rich | Replace | Insert below | Clipboard restored | Focus return | Ruling | Notes |
|---|---|---|---|---|---|---|---|---|---|
| Word (`WINWORD.EXE`) | UIA | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | support | user manual pass 2026-10-22 |
| Excel cell edit (`EXCEL.EXE`) | UIA | ✅ | n/a | ✅ | ✅ | ✅ | ✅ | support | user manual pass 2026-10-22; new line = Alt+Enter |
| Outlook classic (`OUTLOOK.EXE`) | UIA | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | support | user manual pass 2026-10-22 |
| New Outlook (`olk.exe`) | clipboard | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | support | user manual pass 2026-10-22 |
| Notepad (`Notepad.exe`) | UIA | ✅ | n/a | ✅ | ✅ | ✅ | ✅ | support | scripted smoke + user manual pass 2026-10-22; typing guard pass |
| Chrome textarea (`chrome.exe`) | clipboard | ✅ | n/a | ✅ | ✅ | ✅ | ✅ | support | user manual pass 2026-10-22 |
| Chrome contenteditable (`chrome.exe`) | clipboard | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | support | user manual pass 2026-10-22 |
| Edge input (`msedge.exe`) | clipboard | ✅ | n/a | ✅ | ✅ | ✅ | ✅ | support | user manual pass 2026-10-22 |
| Zalo (`Zalo.exe`) | clipboard | ✅ | n/a | ✅ | ✅ | ✅ | ✅ | support | user manual pass 2026-10-22; new line = Shift+Enter, no send |
| Telegram (`Telegram.exe`) | clipboard | ✅ | n/a | ✅ | ✅ | ✅ | ✅ | support | user manual pass 2026-10-22; new line = Shift+Enter, no send |
| VS Code (`Code.exe`) | clipboard | ✅ | n/a | ✅ | ✅ | ✅ | ✅ | support | user manual pass 2026-10-22 |
| Windows Terminal (`WindowsTerminal.exe`) | UIA / Ctrl+Shift+C | ✅ | n/a | n/a | n/a | ✅ | ✅ | support (Copy-only) | user manual pass 2026-10-22; Replace/Insert disabled, no ^C |
| Google Docs in Chrome | clipboard | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ | support | user manual pass 2026-10-22 |
| Elevated Notepad | — | — | — | — | — | ✅ | ✅ | unsupported | user manual pass 2026-10-22; message shown, nothing pasted |
| Delayed-paste target (`tools/delayed-paste-test-target.ps1`) | UIA → clipboard | ✅ | n/a | ✅ | ✅ | ✅ | ✅ | support | user manual pass 2026-10-22 |

## Known degradations (by design)

- Only whitelisted clipboard formats are restored: text, HTML, RTF, DIB/DIBV5, PNG, file
  lists (HDROP). App-private formats are dropped (e.g. Office's own formats, Explorer's
  cut/copy marker: a restored "cut" file list pastes as a copy).
- The target's own Ctrl+C during capture is a normal clipboard write, so it may appear in
  Win+V history / cloud clipboard. Our writes (payload, restores) are tagged to stay out.
- An app that reads the pasted data later than 3 s after Ctrl+V gets the restored (old)
  clipboard instead.
- Keys typed between the hotkey and the popup taking focus are dropped (not forwarded).
- Paste waits ~100–400 ms after putting the payload on the clipboard, so clipboard watchers
  (e.g. `msrdc.exe` for Remote Desktop/WSLg, which ignores the exclusion tag) are done
  before Ctrl+V; otherwise the target's paste can fail silently.
- Terminals: Replace / Insert below disabled (Copy only).
- Replace keeps plain text, or sanitized HTML (bold, italic, lists, headings, quotes, code,
  links the user wrote) for generated answers in Word / Outlook classic / new Outlook. The
  original paragraph formatting of the replaced text is not kept.
- Word / Outlook selection containing a picture, chart or other embedded object: Replace is
  refused (it would delete the object); Insert below and Copy work.
- Excel "Ready" mode (a cell selected, not being edited; detected through UI Automation):
  results with line breaks or tabs are not pasted (they would fill neighbouring cells) and
  Insert below is off; single-line results replace the cell unless they start like a
  formula (`=`, `+`, `-`, `@`). In edit mode (F2) both work. If UI Automation cannot tell
  (first press after start, 60 s cool-down after a slow call), Excel is treated as a
  selected cell.
- The target's own Ctrl+C during capture lands in Win+V history / cloud clipboard when
  either is on, like any copy the user makes. No prompt: pressing the hotkey is the go-ahead.
  Privacy → "UI Automation only" never copies but cannot read browsers, chat apps or VS Code.
- Quitting within ~3 s of a paste can leave the clipboard without the restored content (no
  quit path yet; the tray Quit will wait for a running paste).

## Clipboard history / cloud leak (record per test run)

| Setting | Value |
|---|---|
| Clipboard history (`HKCU\Software\Microsoft\Clipboard\EnableClipboardHistory`) | |
| Cloud sync | |
| Capture via clipboard → entry in Win+V? | |
| Paste payload → entry in Win+V? | |
| Restore → extra entry in Win+V? | |

## Test environment

| Field | Value |
|---|---|
| OS build | |
| DPI / monitors | |
| IME | |
| App versions | |
| Date / tester | |
