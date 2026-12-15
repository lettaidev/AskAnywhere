# AskAnywhere

Smart-pen AI for any Windows app. Select text, press **Ctrl+Alt+Space**, and a compact popup
next to the caret runs a command or your own question against **your** AI provider. Then
**Replace** the text, **Insert below** it, or **Copy** the answer.

Bring your own API key. No backend, no telemetry of its own. English and Vietnamese UI.

**Status: pre-alpha.** The core loop works end to end. Pushing a `vX.Y.Z` tag builds the
Windows installer and publishes it; installed apps update themselves (signed with the updater
key; the installer has no Authenticode signature yet, so SmartScreen warns once). See the
[development roadmap](docs/development-roadmap.md).

## Features

- **Any app:** Word, Excel, Outlook, browsers, Google Docs, VS Code, chat apps and more
  ([app compatibility matrix](docs/app-compatibility-matrix.md)). Terminals are Copy only.
- **Commands:** Ask, Explain, Summarize, Translate, Rewrite, plus your own; edit, reorder,
  give each its own hotkey and model. Or type any question, with or without a selection.
- **Screen area (Ctrl+Alt+S):** drag over part of the screen and ask about it with a vision
  model. The picture is never saved.
- **Any provider:** every OpenAI- or Anthropic-compatible server, cloud or local. You type in
  the endpoint yourself; the app suggests no provider.
- **Per-app rules, privacy controls, opt-in encrypted history** (off by default).
- **Tray app:** pause hotkeys, history, signed updates. A first-run guide sets up the provider.

What is sent where: [privacy statement](docs/privacy-statement.md).

## User guide

### Install

Download `AskAnywhere_x.y.z_x64-setup.exe` from the
[releases page](https://github.com/lettaidev/AskAnywhere/releases/latest) and run it.
No admin rights needed; Windows 10 1809 or newer. The installer is not code-signed yet: if
SmartScreen shows "Windows protected your PC", click **More info → Run anyway**. Later
versions install themselves (tray → "Install update … and restart", or Settings → About).

AskAnywhere has no main window. When you start it (or start it again while it runs), a small
"AskAnywhere is running" screen shows the hotkey for a few seconds; click it to close it
sooner. It does not appear when Windows starts AskAnywhere at login, or while the first-run
guide is open (starting it again then brings the guide to the front).

### Set up a provider

The first-run guide asks for each detail by hand (change them later in Settings → AI):

- **Name** of your choice.
- **API format:** OpenAI-compatible or Anthropic-compatible.
- **Endpoint URL**, complete and used as typed, e.g. `https://host/v1/chat/completions`.
- **API key** (optional, e.g. for a local server).
- **Models:** one or more; one is the default.

### Ask about selected text

1. Select text in any app (or select nothing to just ask a question).
2. Press **Ctrl+Alt+Space**.
3. Pick a command (arrow keys + Enter, or Alt+1…9) or type a question and press Enter.
4. When the answer is ready: **Replace**, **Insert below** or **Copy**.

With several models set up, a model menu at the top of the popup picks one. The pick is
remembered for every new popup, also after a restart, and overrides the commands' own models
until you pick **Auto** (the command's own model, else the default).

Esc closes the popup. **Quit** (next to Settings at the bottom) exits AskAnywhere.

### Popup keys

| Key | Action |
|---|---|
| Alt+1…9 | Run command 1–9 (plain 1–9 while the command list has focus) |
| Enter | Send the question. After an answer: a follow-up if you typed one, else the default action (Translate, Rewrite and typed questions: Replace; Ask, Explain, Summarize: Copy; set per command). After an error: Retry |
| Shift+Enter | New line in the question |
| Ctrl+Enter | Insert below |
| Ctrl+Shift+C | Copy |
| Ctrl+R | Regenerate / Retry |
| Ctrl+, | Settings |
| Esc | Stop while answering, else close |

### Screen area

1. Press **Ctrl+Alt+S** (or tray → **Capture screen area**, or the same button in the popup
   header).
2. Drag over any part of the screen. Esc or right-click cancels.
3. The popup shows a thumbnail. Pick a command or type a question.
4. **Copy** (Enter) or **Insert** at the caret (Ctrl+Enter). Replace is not offered.

- Insert works in the app you started from. It is not offered in terminals, admin apps or
  password fields, nor in a popup opened from the tray (Copy only). The popup header button
  keeps the app, so Insert still pastes there.
- It needs a model that can read images (vision). With another model the popup says "This
  model can't read images"; with several models, pick a vision model in the model menu and
  Retry (the area is kept).
- Capture is refused over apps blocked in Settings → Apps (e.g. password managers).
- The picture stays in memory only and is never saved.
- Change the hotkey in Settings → General. On Polish and similar keyboard layouts, AltGr+S
  can't type its letter while AskAnywhere runs, and JetBrains IDEs use Ctrl+Alt+S for their
  settings; pick another hotkey if either gets in your way.

### Tray icon

Near the clock. Windows 11 may hide it under **^**; drag it onto the taskbar to keep it
visible. Left click opens Settings. The menu has Capture screen area, Settings, Pause hotkeys /
Resume hotkeys, History, About and Quit, plus "Install update … and restart" when a new
version is out.

### Settings

Open from the popup (Settings or Ctrl+,) or the tray. Sections:

- **General:** hotkeys (main and screen area), language, theme, start with Windows, close the
  popup on an outside click.
- **AI:** providers and their models (several per provider, one default), Test connection,
  rules for every command.
- **Commands:** edit, reorder, add your own, own hotkeys and models.
- **Apps:** how AskAnywhere reads from and pastes into each app; block an app.
- **Privacy:** tell the AI the app name or not, UI Automation only (never copy), history (off
  by default, encrypted).
- **Advanced:** export/import settings (API keys are not exported), longest selection sent.
- **About:** updates, privacy, third-party licenses.

### Uninstall

Windows Settings → Apps → AskAnywhere. Tick "Delete the application data" to also remove
settings, history, logs and the saved API keys.

## Hướng dẫn sử dụng

Chọn văn bản ở bất kỳ ứng dụng Windows nào, nhấn **Ctrl+Alt+Space**, một cửa sổ nhỏ hiện cạnh
con trỏ để chạy lệnh hoặc câu hỏi của bạn với nhà cung cấp AI **của bạn**. Sau đó **Thay thế**
văn bản, **Chèn bên dưới** hoặc **Sao chép** câu trả lời. Dùng khóa API của bạn; không máy chủ
riêng, không tự thu thập dữ liệu. Giao diện tiếng Anh và tiếng Việt. Trạng thái: **pre-alpha**
(bộ cài chưa ký mã Authenticode nên SmartScreen cảnh báo lần đầu; ứng dụng tự cập nhật).

- **Mọi ứng dụng:** Word, Excel, Outlook, trình duyệt, Google Docs, VS Code, ứng dụng chat…
  ([bảng tương thích](docs/app-compatibility-matrix.md)). Terminal chỉ Sao chép.
- **Lệnh:** Hỏi, Giải thích, Tóm tắt, Dịch, Viết lại và lệnh riêng của bạn; sửa, sắp xếp, gán
  phím tắt và model riêng. Hoặc gõ câu hỏi bất kỳ, có hay không có đoạn chọn.
- **Vùng màn hình (Ctrl+Alt+S):** kéo chọn một phần màn hình rồi hỏi với model vision. Ảnh
  không bao giờ được lưu.
- **Mọi nhà cung cấp:** máy chủ tương thích OpenAI hoặc Anthropic, trên đám mây hoặc trên máy
  này. Bạn tự nhập endpoint; ứng dụng không gợi ý nhà cung cấp nào.
- **Quy tắc theo ứng dụng, quyền riêng tư, lịch sử mã hóa** (tắt mặc định).
- **Ứng dụng khay:** tạm dừng phím tắt, lịch sử, cập nhật có chữ ký. Trình hướng dẫn lần đầu
  giúp kết nối nhà cung cấp.

Những gì được gửi đi và gửi đến đâu: [quyền riêng tư](docs/privacy-statement.md).

### Cài đặt

Tải `AskAnywhere_x.y.z_x64-setup.exe` từ
[trang phát hành](https://github.com/lettaidev/AskAnywhere/releases/latest) rồi chạy.
Không cần quyền quản trị; Windows 10 1809 trở lên. Bộ cài chưa được ký mã: nếu SmartScreen hiện
"Windows protected your PC", bấm **More info → Run anyway**. Các bản sau tự cài (khay → "Cài
bản cập nhật … và khởi động lại", hoặc Cài đặt → Giới thiệu).

AskAnywhere không có cửa sổ chính. Khi bạn mở ứng dụng (hoặc mở lại khi nó đang chạy), một màn
hình nhỏ "AskAnywhere đang chạy" hiện phím tắt trong vài giây; nhấp vào để đóng sớm. Màn hình
này không hiện khi Windows tự mở AskAnywhere lúc đăng nhập, hay khi trình hướng dẫn lần đầu đang
mở (mở lại ứng dụng khi đó sẽ đưa trình hướng dẫn lên trước).

### Kết nối nhà cung cấp AI

Trình hướng dẫn lần đầu hỏi từng thông tin, nhập tay (đổi sau trong Cài đặt → AI):

- **Tên** tùy chọn.
- **Định dạng API:** OpenAI-compatible hoặc Anthropic-compatible.
- **URL endpoint** đầy đủ, dùng đúng như đã nhập, ví dụ `https://host/v1/chat/completions`.
- **Khóa API** (không bắt buộc, ví dụ với máy chủ chạy trên máy này).
- **Model:** một hoặc nhiều; một model là mặc định.

Mọi máy chủ tương thích OpenAI hoặc Anthropic đều dùng được, trên đám mây hoặc trên máy này.
Ứng dụng không gợi ý nhà cung cấp nào.

### Hỏi về văn bản đã chọn

1. Chọn văn bản ở bất kỳ ứng dụng nào (không chọn gì thì vẫn hỏi được).
2. Nhấn **Ctrl+Alt+Space**.
3. Chọn lệnh (phím mũi tên + Enter, hoặc Alt+1…9) hoặc gõ câu hỏi rồi nhấn Enter.
4. Khi có câu trả lời: **Thay thế**, **Chèn bên dưới** hoặc **Sao chép**.

Có nhiều model thì một menu model ở trên cùng cửa sổ chọn model. Lựa chọn được nhớ cho mọi cửa sổ
mới, kể cả sau khi khởi động lại, và thay model riêng của lệnh cho đến khi chọn **Tự động**
(model riêng của lệnh, nếu không có thì model mặc định).

Esc để đóng cửa sổ. **Thoát** (cạnh Cài đặt ở dưới cùng) để tắt AskAnywhere.

### Phím trong cửa sổ

| Phím | Tác dụng |
|---|---|
| Alt+1…9 | Chạy lệnh 1–9 (phím 1–9 khi danh sách lệnh đang được chọn) |
| Enter | Gửi câu hỏi. Sau câu trả lời: hỏi tiếp nếu đã gõ, nếu không thì thao tác mặc định (Dịch, Viết lại và câu hỏi tự gõ: Thay thế; Hỏi, Giải thích, Tóm tắt: Sao chép; đổi được theo lệnh). Sau lỗi: Thử lại |
| Shift+Enter | Xuống dòng trong câu hỏi |
| Ctrl+Enter | Chèn bên dưới |
| Ctrl+Shift+C | Sao chép |
| Ctrl+R | Tạo lại / Thử lại |
| Ctrl+, | Cài đặt |
| Esc | Dừng khi đang trả lời, nếu không thì đóng |

### Chụp vùng màn hình

1. Nhấn **Ctrl+Alt+S** (hoặc khay → **Chụp vùng màn hình**, hoặc nút cùng tên trên đầu cửa
   sổ).
2. Kéo chọn một phần màn hình. Esc hoặc nhấp chuột phải để hủy.
3. Cửa sổ hiện ảnh thu nhỏ. Chọn lệnh hoặc gõ câu hỏi.
4. **Sao chép** (Enter) hoặc **Chèn** tại con trỏ (Ctrl+Enter). Không có Thay thế.

- Chèn dán vào ứng dụng bạn bắt đầu. Không chèn vào terminal, ứng dụng quản trị hay ô mật
  khẩu, và cửa sổ mở từ khay chỉ Sao chép. Nút trên đầu cửa sổ giữ nguyên ứng dụng, nên Chèn
  vẫn dán vào đó.
- Cần model đọc được hình ảnh (vision). Với model khác, cửa sổ báo "Model này không đọc được
  hình ảnh"; khi có nhiều model, chọn model vision trong menu model rồi bấm Thử lại (vùng chụp
  được giữ lại).
- Không chụp được trên ứng dụng bị chặn trong Cài đặt → Ứng dụng (ví dụ trình quản lý mật khẩu).
- Ảnh chỉ nằm trong bộ nhớ, không bao giờ được lưu.
- Đổi phím tắt trong Cài đặt → Chung. Trên bố cục bàn phím kiểu Ba Lan, AltGr+S không gõ được
  ký tự của nó khi AskAnywhere đang chạy, và IDE JetBrains dùng Ctrl+Alt+S để mở Cài đặt; nếu
  vướng, hãy chọn phím khác.

### Biểu tượng khay

Gần đồng hồ. Windows 11 có thể ẩn dưới **^**; kéo ra thanh tác vụ để luôn thấy. Nhấp trái mở
Cài đặt. Menu có Chụp vùng màn hình, Cài đặt, Tạm dừng phím tắt / Bật lại phím tắt, Lịch sử,
Giới thiệu và Thoát, cùng "Cài bản cập nhật … và khởi động lại" khi có phiên bản mới.

### Cài đặt

Mở từ cửa sổ (Cài đặt hoặc Ctrl+,) hoặc từ khay. Các mục:

- **Chung:** phím tắt (chính và vùng màn hình), ngôn ngữ, giao diện sáng/tối, khởi động cùng Windows,
  đóng cửa sổ khi nhấp ra ngoài.
- **AI:** nhà cung cấp và model (nhiều model mỗi nhà cung cấp, một mặc định), kiểm tra kết nối,
  quy tắc cho mọi lệnh.
- **Lệnh:** sửa, sắp xếp, thêm lệnh riêng, phím tắt và model riêng.
- **Ứng dụng:** cách AskAnywhere đọc và dán vào từng ứng dụng; chặn ứng dụng.
- **Quyền riêng tư:** có báo tên ứng dụng cho AI hay không, chỉ dùng UI Automation (không bao
  giờ sao chép), lịch sử (tắt mặc định, được mã hóa).
- **Nâng cao:** xuất/nhập cài đặt (khóa API không được xuất), độ dài tối đa của đoạn chọn gửi đi.
- **Giới thiệu:** cập nhật, quyền riêng tư, giấy phép bên thứ ba.

### Gỡ cài đặt

Cài đặt Windows → Ứng dụng → AskAnywhere. Chọn "Delete the application data" để xóa luôn cài
đặt, lịch sử, nhật ký và khóa API đã lưu.

## Development

### Stack and layout

Tauri 2 · Rust (cargo workspace) · Svelte 5 + Vite + TypeScript · pnpm. Windows 10 1809+ /
Windows 11.

```
crates/askanywhere-core/      platform-agnostic logic (never depends on windows/tauri)
crates/askanywhere-platform/  OS integration (Windows impl under src/windows/)
src-tauri/                    app shell: windows, IPC commands + capabilities, plugins
ui/                           Svelte UI (popup, settings, history, first-run guide windows)
tools/                        test, measurement, signing, release and license scripts
docs/                         architecture, standards, roadmap, app compatibility matrix
```

Read [code standards](docs/code-standards.md) before contributing (redaction, IPC, FFI rules).

### Prerequisites

- Rust: version pinned in `rust-toolchain.toml`, installed by rustup.
- Node 24 (as in CI) and pnpm 11 (pinned in `package.json`).
- Visual Studio Build Tools with the **Desktop development with C++** workload (MSVC +
  Windows SDK).
- WebView2 runtime (preinstalled on Windows 11).

### Run

```sh
pnpm install --frozen-lockfile
pnpm tauri dev          # launch screen, then hidden: press Ctrl+Alt+Space or use the tray icon
```

### Checks (same as CI)

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
pnpm -C ui check
pnpm -C ui test
pnpm audit --prod
cargo deny check        # needs `cargo install cargo-deny`
```

CI also checks with `cargo tree` that `askanywhere-core` stays free of windows/tauri
dependencies (see `.github/workflows/ci.yml`).

Optional, costs tokens: test against a real provider (env `ASKANYWHERE_LIVE_*`, see the header
of `crates/askanywhere-core/tests/live_provider_test.rs`):

```sh
cargo test -p askanywhere-core --test live_provider_test -- --ignored --nocapture --test-threads=1
```

### Build

```sh
pnpm tauri build        # NSIS installer in target/release/bundle/nsis/
```

Releases, signing and updater keys: [deployment guide](docs/deployment-guide.md).

### Troubleshooting

- **`LNK1104: cannot open file 'msvcrt.lib'`:** the newest Visual Studio install has an
  incomplete C++ toolset. Install the C++ workload there, or run cargo from an "x64 Native
  Tools" prompt of a complete install (e.g. VS 2022 Build Tools `vcvars64.bat`).
- **Logs:** `%LOCALAPPDATA%\com.askanywhere.app\logs\askanywhere.log` (5 × 1 MB, never
  contains user text).

## Docs

- [Project overview & PDR](docs/project-overview-pdr.md)
- [System architecture](docs/system-architecture.md)
- [Code standards](docs/code-standards.md)
- [Development roadmap](docs/development-roadmap.md)
- [App compatibility matrix](docs/app-compatibility-matrix.md)
- [Privacy statement](docs/privacy-statement.md)
- [Deployment guide](docs/deployment-guide.md)

## License

MIT, see [LICENSE](LICENSE). Installers and update manifests are published on this
repository's [Releases](https://github.com/lettaidev/AskAnywhere/releases) page by the
release workflow. Third-party licenses: Settings → About
(`node tools/third-party-notices.mjs` regenerates the list).
