# AskAnywhere privacy statement

AskAnywhere has no server of its own and no telemetry of its own. This page lists everything the app
sends, stores and deletes. (Tiếng Việt bên dưới.)

## What is sent, and where

| When | What | To |
|---|---|---|
| You run a command or send a question | The selected text, your question (and follow-ups), the command's instruction, your AI rules and — unless turned off in Settings → Privacy — the app's name (e.g. "Microsoft Word"; never window titles, file names or web addresses) | The AI provider **you** configured, over HTTPS (plain HTTP only to a server on this PC) |
| Test connection / model list | Your API key, a tiny test request | That same provider |
| Once a day (turn off in Settings → About) | A request for the public version file `latest.json` — no text, settings or identifiers of yours | GitHub (`github.com/lettaidev/askanywhere-releases`) |
| You choose to install an update | A download of the signed installer | GitHub (same repository) |
| You click a link in an answer and confirm | The link | Your web browser |

AskAnywhere itself sends nothing else. The provider's own privacy policy applies to what it
receives. The Windows components it uses (the Microsoft Edge WebView2 runtime, the installer's
WebView2 setup) follow your Windows diagnostic-data settings.

## What is stored on this PC

| What | Where | Protection |
|---|---|---|
| Settings (providers without keys, commands, rules, preferences) | `%APPDATA%\com.askanywhere.app\settings.json` (+ `.bak`) | Your Windows account |
| API keys | Windows Credential Manager (`AskAnywhere/api-key/…`), this PC only (never roams) | Windows |
| History of answers — **off by default** | `%LOCALAPPDATA%\com.askanywhere.app\history.jsonl` (newest 1,000) | Encrypted with Windows DPAPI for your account only |
| Logs | `%LOCALAPPDATA%\com.askanywhere.app\logs\` (5 × 1 MB) | Never contain your text or keys (automated canary test) |
| Web view data | `%LOCALAPPDATA%\com.askanywhere.app\EBWebView\` | Your Windows account |

The selected text is read through UI Automation, or — when an app does not support it and
"UI Automation only" is off — by a Ctrl+C that AskAnywhere sends after you press the hotkey.
Your previous clipboard is put back right after. That copy can briefly appear in Windows
clipboard history (Win+V) and, if you enabled it, Windows clipboard sync; turn on
Settings → Privacy → "Never copy to read a selection" to avoid that.

Crash reports: AskAnywhere opts out of Windows Error Reporting for its own process, so its
memory (which can hold your text) is not collected. A crash of the embedded web view
(Microsoft Edge WebView2) may leave a dump under `EBWebView\Crashpad`, inside the app's own
data folder; whether WebView2 reports it to Microsoft follows your Windows diagnostic-data
setting.

## Deleting your data

- History: Settings → Privacy → Delete saved history (or turn history off).
- Keys: remove a provider in Settings → AI.
- Everything: uninstall with **"Delete the application data"** ticked. That removes both data
  folders, every AskAnywhere key in Credential Manager and the crash-report opt-out. (Any
  uninstall removes the startup entry.) Updates never delete anything.

---

# Quyền riêng tư của AskAnywhere

AskAnywhere không có máy chủ riêng và không thu thập dữ liệu sử dụng.

**Dữ liệu được gửi đi:**
- Khi bạn chạy lệnh: văn bản đã chọn, câu hỏi, chỉ dẫn của lệnh, quy tắc AI và (trừ khi tắt
  trong Quyền riêng tư) tên ứng dụng — chỉ tới nhà cung cấp AI do **bạn** cài đặt, qua HTTPS.
- Mỗi ngày một lần (tắt được trong Giới thiệu): yêu cầu tệp phiên bản công khai từ GitHub,
  không kèm văn bản, cài đặt hay mã định danh nào của bạn.
- Khi bạn chọn cài bản cập nhật: tải bộ cài đã ký từ cùng kho GitHub đó.
- Ngoài ra AskAnywhere không gửi gì khác. Các thành phần Windows mà ứng dụng dùng (WebView2)
  tuân theo cài đặt dữ liệu chẩn đoán của Windows.

**Dữ liệu lưu trên máy:** cài đặt (không có khóa) trong `%APPDATA%\com.askanywhere.app`; khóa
API trong Windows Credential Manager (chỉ máy này); lịch sử câu trả lời **mặc định tắt**, nếu
bật thì được mã hóa bằng DPAPI theo tài khoản Windows của bạn; nhật ký không bao giờ chứa văn
bản hay khóa của bạn.

**Xóa dữ liệu:** Quyền riêng tư → Xóa mọi câu trả lời đã lưu; xóa nhà cung cấp để xóa khóa;
gỡ cài đặt và chọn **"Delete the application data"** để xóa toàn bộ thư mục dữ liệu, mọi khóa
AskAnywhere trong Credential Manager và mục khởi động cùng Windows.
