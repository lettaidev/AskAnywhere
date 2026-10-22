# Beta-0 — private beta checklist

Date: 2026-10-22 · Build: `pnpm tauri build` on `main` (phase 5) · unsigned, private testers only

## Artifact

- `target/release/bundle/nsis/AskAnywhere_0.1.0_x64-setup.exe` — 2.29 MiB, per-user NSIS
  install, x64, Windows 10 1809+ / 11 (WebView2 runtime needed; preinstalled on Windows 11).
- Unsigned: Windows SmartScreen shows "Windows protected your PC" → **More info → Run
  anyway**. Send the file only through a private channel; share its SHA-256 alongside
  (`Get-FileHash .\AskAnywhere_0.1.0_x64-setup.exe`).

## Release checklist (plan step 8)

| Item | State |
|---|---|
| Hotkey (default Ctrl+Alt+Space, changeable in Settings) | built; GUI round pending |
| Popup: capture → commands/prompt → stream → Replace / Insert below / Copy | phase 3 live PASS; GUI round pending |
| 3 provider families (OpenAI-compatible cloud, Anthropic-compatible, local Ollama/LM Studio) | DeepSeek both formats live PASS; local pending |
| Commands: edit, custom, reorder, on/off, answer language, per-command provider | built; GUI round pending |
| Settings: General / AI / Commands / Advanced, export/import (no keys) | built; GUI round pending |
| Blocklist (password managers never read) | phase 2/3, unchanged |
| Terminals Copy-only, elevated targets refused | phase 2/3, unchanged |
| FFI guards on every Win32 callback | unchanged |
| Unsigned installer + manual update instructions (below) | done |
| 3–5 testers | user |

## Instructions for testers

1. Run the installer (SmartScreen: More info → Run anyway). AskAnywhere starts hidden: no
   window, no tray icon yet.
2. Select text in any app, press **Ctrl+Alt+Space**. First time: the popup says no provider →
   Enter → Settings opens on the AI tab → add a provider (preset + API key) → Test connection
   → Save.
3. Use it: Alt+1…9 run commands; type a question; Enter applies the answer (Replace by
   default for rewrite commands). Settings: popup → "Settings" or Ctrl+,.
4. **Update to a newer Beta build**: run the new installer over the old one (no uninstall
   needed). Settings and API keys stay (settings in `%APPDATA%\com.askanywhere.app`, keys in
   Windows Credential Manager).
5. **Quit** (no tray yet): Task Manager → AskAnywhere → End task.
6. **Report problems** with: app + what you did + what happened. Logs:
   `%LOCALAPPDATA%\com.askanywhere.app\logs\askanywhere.log` (never contains your text or
   keys).

## Known limits of Beta-0

- No tray/onboarding/updater/history (phase 7); no per-app rules UI or rich paste (phase 6).
- Unsigned build; SmartScreen warning every new version.

## Unresolved questions
- Tester list and channel (user).
