# AskAnywhere

Smart-pen AI for any Windows app: select text → press **Ctrl+Alt+Space** → a compact popup
near the caret runs a command (Ask, Explain, Summarize, Translate, Rewrite, or your own) or a
free prompt against your own AI provider → **Replace**, **Insert below** or **Copy**. Bring your own API key; no backend, no telemetry of its own.

Status: **pre-alpha** — the core loop works (capture → your AI provider → streamed answer →
Replace / Insert below / Copy). Providers (typed in by hand: name, API format, complete endpoint
URL, optional key; any OpenAI- or Anthropic-compatible server, cloud or local), commands (edit, reorder, custom, own hotkeys), per-app rules, privacy,
hotkey, language, theme and export/import live in the settings window (popup → Settings or
Ctrl+,, or the tray icon). The tray has Pause/Resume, History (opt-in, encrypted, off by
default), About and Quit; a first-run guide sets up the provider. Signed auto-update and the
release pipeline are built; the first public release waits for code signing. See
[development roadmap](docs/development-roadmap.md).

## User guide

**Install.** Run `AskAnywhere_x.y.z_x64-setup.exe` (no admin needed; Windows 10 1809 or newer).
The first-run guide sets up an AI provider by hand: name, API format (OpenAI-compatible or
Anthropic-compatible, you pick it), complete endpoint URL (e.g. `https://host/v1/chat/completions`,
used as typed), optional API key, models. Any OpenAI- or Anthropic-compatible server works, cloud
or on this computer. The app suggests no provider.

**Use.** Select text in any app → **Ctrl+Alt+Space** → pick a command (arrow keys + Enter,
or Alt+1…9) or type a question → **Replace**, **Insert below** or **Copy**. With nothing
selected you can still ask anything. With several models set up, the model menu at the top
picks one. The pick is remembered: every new popup starts on it, also after a restart, and it
overrides the commands' own models until you pick Auto (the command's own model, else the
default). Esc closes the popup; Quit (next to Settings at the bottom) exits AskAnywhere.

**Screen area.** Press **Ctrl+Alt+S** (or tray → **Capture screen area**, or the same button in
the popup header), then drag over any part of the screen. Esc or right-click cancels. The
header button closes the popup and starts the selection on the same app, so Insert still pastes
there (a popup opened from the tray stays Copy only). The popup shows a thumbnail: pick a
command or type a question → **Copy** (Enter) or **Insert** (Ctrl+Enter, at the caret; not in
terminals, admin apps or password fields). Replace is not offered for a screen area. It needs a
model that can read images (vision). With another model the popup says "This model can't read
images"; with several models, pick a vision model in the popup's model menu and Retry (the area
is kept). The picture is never saved. The hotkey can be changed in Settings → General.

**Tray icon** (near the clock; Windows 11 may hide it under ^ — drag it onto the taskbar to
keep it visible): left click opens Settings; the menu has Capture screen area, Pause/Resume,
History, About, Quit and, when a new version is out, "Install update … and restart".

**Settings:** AI providers and their models (several per provider, one default), commands
(edit, reorder, your own, own hotkeys), per-app rules, privacy, history (off by default,
encrypted), hotkeys (main and screen area), language, theme, export/import, updates. What is sent where: [privacy statement](docs/privacy-statement.md).

**Uninstall:** Windows Settings → Apps → AskAnywhere. Tick "Delete the application data" to
also remove settings, history, logs and the saved API keys.

## Hướng dẫn sử dụng

**Cài đặt.** Chạy `AskAnywhere_x.y.z_x64-setup.exe` (không cần quyền quản trị; Windows 10
1809 trở lên). Trình hướng dẫn lần đầu giúp kết nối nhà cung cấp AI, nhập tay: tên, định dạng
API (OpenAI-compatible hoặc Anthropic-compatible, bạn tự chọn), URL endpoint đầy đủ (ví dụ
`https://host/v1/chat/completions`, dùng đúng như đã nhập), khóa API (không bắt buộc) và các model.
Mọi máy chủ tương thích OpenAI hoặc Anthropic đều dùng được, trên đám mây hoặc trên máy này.
Ứng dụng không gợi ý nhà cung cấp nào.

**Sử dụng.** Chọn văn bản ở bất kỳ ứng dụng nào → **Ctrl+Alt+Space** → chọn lệnh (phím mũi
tên + Enter, hoặc Alt+1…9) hoặc gõ câu hỏi → **Thay thế**, **Chèn bên dưới** hoặc **Sao
chép**. Không chọn gì vẫn hỏi được. Có nhiều model thì menu model ở trên cùng chọn model.
Lựa chọn được nhớ: mỗi cửa sổ mới bắt đầu với model đó, kể cả sau khi khởi động lại, và thay
thế model riêng của lệnh cho đến khi chọn Tự động (model riêng của lệnh, nếu không có thì model
mặc định). Esc để đóng.

**Chụp vùng màn hình.** Nhấn **Ctrl+Alt+S** (hoặc khay → **Chụp vùng màn hình**, hoặc nút cùng tên
trên đầu cửa sổ), rồi kéo chọn một phần màn hình. Esc hoặc nhấp chuột phải để hủy. Nút trên đầu
cửa sổ đóng cửa sổ và chọn vùng trên cùng ứng dụng, nên Chèn vẫn dán vào đó (cửa sổ mở từ khay chỉ
Sao chép). Cửa sổ hiện ảnh thu nhỏ: chọn lệnh
hoặc gõ câu hỏi → **Sao chép** (Enter) hoặc **Chèn** (Ctrl+Enter, tại con trỏ; không chèn vào
terminal, ứng dụng quản trị hay ô mật khẩu). Không có **Thay thế** với vùng màn hình. Cần model
đọc được hình ảnh (vision). Với model khác, cửa sổ báo "Model này không đọc được hình ảnh"; khi
có nhiều model, chọn model vision trong menu model của cửa sổ rồi bấm Thử lại (vùng chụp được
giữ lại). Ảnh không bao giờ được lưu. Phím tắt đổi được trong Cài đặt → Chung. Trên bố cục
bàn phím kiểu Ba Lan, AltGr+S không gõ được ký tự của nó khi AskAnywhere đang chạy; IDE JetBrains
dùng Ctrl+Alt+S để mở Cài đặt, nếu trùng hãy chọn phím khác.

**Biểu tượng khay** (gần đồng hồ; Windows 11 có thể ẩn dưới ^ — kéo ra thanh tác vụ để luôn
thấy): nhấp trái mở Cài đặt; menu có Chụp vùng màn hình, Tạm dừng/Tiếp tục, Lịch sử, Giới
thiệu, Thoát và, khi có phiên bản mới, "Cài bản cập nhật … và khởi động lại".

**Gỡ cài đặt:** Cài đặt Windows → Ứng dụng → AskAnywhere. Chọn "Delete the application data"
để xóa luôn cài đặt, lịch sử, nhật ký và khóa API đã lưu.
[Quyền riêng tư](docs/privacy-statement.md).

## Stack

Tauri 2 · Rust (cargo workspace) · Svelte 5 + Vite + TypeScript · pnpm. Windows 10 1809+ / Windows 11.

```
crates/askanywhere-core/      platform-agnostic logic (never depends on windows/tauri)
crates/askanywhere-platform/  OS integration (Windows impl under src/windows/)
src-tauri/                    app shell: windows, IPC commands + capabilities, plugins
ui/                           Svelte UI (popup, settings, history, first-run guide windows)
docs/                         architecture, standards, roadmap, app compatibility matrix
```

## Development setup

Prerequisites: Rust (version pinned in `rust-toolchain.toml`, installed by rustup),
Node 24, pnpm 11, Visual Studio Build Tools with the **Desktop development with C++**
workload (MSVC + Windows SDK), WebView2 runtime (preinstalled on Windows 11).

```sh
pnpm install --frozen-lockfile
pnpm tauri dev          # app starts hidden (popup window pre-created, not shown)
```

Checks (same as CI):

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pnpm -C ui check
pnpm -C ui test
cargo deny check        # needs `cargo install cargo-deny`
# optional, costs tokens: real provider (env ASKANYWHERE_LIVE_*; see the test file header)
cargo test -p askanywhere-core --test live_provider_test -- --ignored --nocapture --test-threads=1
pnpm tauri build        # NSIS installer in target/release/bundle/nsis/
```

> If linking fails with `LNK1104: cannot open file 'msvcrt.lib'`, the newest Visual Studio
> install has an incomplete C++ toolset. Install the C++ workload there, or run cargo from a
> "x64 Native Tools" prompt of a complete install (e.g. VS 2022 Build Tools `vcvars64.bat`).

Logs: `%LOCALAPPDATA%\com.askanywhere.app\logs\askanywhere.log` (5 × 1 MB, never contains user text).

## Docs

- [Project overview & PDR](docs/project-overview-pdr.md)
- [System architecture](docs/system-architecture.md)
- [Code standards](docs/code-standards.md) — read before contributing (redaction, IPC, FFI rules)
- [Development roadmap](docs/development-roadmap.md)
- [App compatibility matrix](docs/app-compatibility-matrix.md)
- [Privacy statement](docs/privacy-statement.md)
- [Deployment guide](docs/deployment-guide.md) — releases, signing, updater keys

## License

Proprietary — see [LICENSE](LICENSE). Installers and update manifests are published to the
public `lettaidev/askanywhere-releases` repository by the release workflow. Third-party
licenses: Settings → About (`node tools/third-party-notices.mjs` regenerates the list).
