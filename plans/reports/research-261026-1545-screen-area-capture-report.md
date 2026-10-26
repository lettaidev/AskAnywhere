# Research — screen area capture (image input + Win32 capture/overlay)

Date 2026-10-26. Feeds `plans/261026-1545-screen-area-capture/`.

## 1. Provider image input

| Server | Shape we send | Limits / notes |
|---|---|---|
| OpenAI Chat Completions | user `content: [{type:"text",text},{type:"image_url",image_url:{url:"data:image/png;base64,…"}}]`; `detail` omitted (= `auto`) | PNG/JPEG/WEBP/GIF; 512 MB payload/request, 1 500 images; per-model patch caps (e.g. 2048 px long side at `high`). [1] |
| Anthropic Messages | user `content: [{type:"image",source:{type:"base64",media_type,data}},{type:"text",text}]` — image **before** text recommended | 10 MB base64/image on Claude API, **5 MB on Bedrock**; 8000 px max; standard tier downscales to 1568 px long side (4.7+: 2576). JPEG/PNG/GIF/WebP. Empty text blocks are rejected → always send non-empty text. [2] |
| Gemini (OpenAI-compatible endpoint) | same as OpenAI, base64 data URL documented | no size limit stated on the compat page. [3] |
| OpenRouter | OpenAI shape | text-only model + image → `404 {"error":{"message":"No endpoints found that support image input"}}`. [4] |
| Ollama `/v1` | OpenAI shape, base64 data URL only (no remote URLs) | vision models only (llava, qwen-vl…); non-vision behaviour version-dependent (older builds silently drop the image). [5] |
| LM Studio | OpenAI shape, base64 | text-only load (no mmproj) → "Model does not support images. Please use a model that does." (UI/API wording from bug tracker). [6] |
| DeepSeek API | OpenAI shape | v4-flash/pro are text-only (vision only on `…-vision-exp`); strict enum parser → error like "unknown variant `image_url`, expected `text`" (wording inferred from gateway docs, not quoted by DeepSeek). [7] |

**Decision for the plan:** long side ≤ 1568 px, PNG; if raw PNG > 3 932 160 B (= 5 MiB base64 / 4 × 3) re-encode JPEG q 0.85, then q 0.6, else fail `imageTooLarge`. 5 MiB base64 cap = strictest known (Bedrock-hosted / compatible gateways) and is far above typical screenshot sizes at 1568 px (PNG 0.2–2 MB).

## 2. "Model can't read images" error bodies (classifier inputs)

Representative shapes (lower-cased substring match on `error.message` + `type`/`code`):

| Source | Status | Body (shape) | Match word |
|---|---|---|---|
| OpenAI non-vision model | 400 | `{"error":{"message":"Invalid content type. image_url is only supported by certain models.","type":"invalid_request_error","param":"messages.[0].content.[1].type"}}` [8] | `image_url` |
| DeepSeek (text model) | 400/422 | `{"error":{"message":"Failed to deserialize the JSON body into the target type: messages[0]: unknown variant `image_url`, expected `text` …","type":"invalid_request_error"}}` [7, unverified wording] | `image_url` |
| OpenRouter | 404 | `{"error":{"message":"No endpoints found that support image input","code":404}}` [4] | `image input` (must win over the 404 → `endpointNotFound` rule) |
| LM Studio | 400 | `{"error":"Model does not support images. Please use a model that does."}` [6, wording from UI reports] | `does not support image` |
| Ollama (newer) | 400/500 | `{"error":"… does not support image input"}` [unverified] | `image input` |
| Groq / vLLM-style text-only | 400 | `"messages[0].content must be a string"` | `content must be a string` |

Negatives to keep out: Anthropic "image exceeds 5 MB maximum" / "many-image requests" (size, not capability) → stay `badRequest`; `model_not_found` with "vision" in a model name → stay `modelNotFound` (so no bare `vision` keyword). Status 401/403/402/429 keep precedence.

## 3. Win32 capture

- **Process DPI:** `src-tauri/windows-app-manifest.xml` declares no DPI awareness; tao 0.37.1 calls `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` when the event loop is created (`tao-0.37.1/src/platform_impl/windows/dpi.rs:20-26`, called from `event_loop.rs:185`). Test binaries never create the loop → the capture thread must call `SetThreadDpiAwarenessContext(PER_MONITOR_AWARE_V2)` itself (Win10 1607+; app requires 1809). Then `GetSystemMetrics(SM_X/YVIRTUALSCREEN, SM_CX/CYVIRTUALSCREEN)` and all mouse coords are physical pixels across mixed-DPI monitors.
- **Grab: recommend GDI `BitBlt(SRCCOPY | CAPTUREBLT)`** from `GetDC(None)` into a 32-bpp top-down DIB section of the virtual-screen size. One call covers all monitors incl. negative origins; ~30–80 ms at 4K; includes layered windows (CAPTUREBLT). Known limits: DRM/protected content black, HDR monitors look washed out, secure desktop (UAC/lock) fails → treat as `screenUnavailable`. Alpha byte undefined → treat pixels as BGR (`GUID_WICPixelFormat32bppBGR`).
- Rejected: **DXGI Desktop Duplication** (per-output, D3D11 device, access-lost handling, rotation, much more code for a single still); **Windows.Graphics.Capture** (WinRT, yellow border/consent, picker-oriented).
- **Overlay:** one `WS_POPUP` window, `WS_EX_TOPMOST | WS_EX_TOOLWINDOW` (no taskbar button), placed exactly on the virtual-screen rect, own thread + own message loop (pattern of `message_only_window.rs`). Not layered: paints the frozen frame itself — precomputed dimmed copy (BGR halved) + undimmed selection blitted from the original + 2 px border; `WM_ERASEBKGND` → 1; invalidate old ∪ new rect only; paint the invalid rect via a back-buffer DC (no flicker). `IDC_CROSS`, `SetCapture` while dragging, ignore `WM_DPICHANGED` (no resize; 1:1 physical pixels). Frame is grabbed **before** the window exists, so the overlay can never be in it.
- **Focus:** the hotkey grants our process foreground rights; overlay thread calls `SetForegroundWindow` (fallback `AttachThreadInput` like `foreground_window::activate_and_verify`). If focus fails, right-click / a click still work (click activates it).
- **WIC encode:** `CoCreateInstance(CLSID_WICImagingFactory)` → `CreateBitmapFromMemory(32bppBGR)` → `CreateBitmapScaler` (`WICBitmapInterpolationModeHighQualityCubic`, Win10+) → `CreateEncoder(GUID_ContainerFormatPng | Jpeg)` on an `IStream` from `SHCreateMemStream` (Win32_UI_Shell, already enabled) → `CreateNewFrame` (JPEG: `ImageQuality` via `IPropertyBag2::Write`) → `WriteSource` (converts to encoder format) → `Commit` → read stream bytes. Needs windows features `Win32_Graphics_Imaging`, `Win32_System_Com_StructuredStorage` (IPropertyBag2), `Win32_System_Variant` (VARIANT), `Win32_UI_HiDpi` (thread DPI context). Same `windows 0.62` crate → no new crate, `deny.toml` unaffected.

## 4. CSP

Thumbnail via `data:` URL → `img-src 'self' data:` (csp + devCsp). `data:` images cannot run script (SVG in `<img>` is inert), make no network request, and AI output can never produce an `<img>` (both sanitizers drop images: `ui/src/lib/markdown-renderer.ts:4`, `crates/askanywhere-core/src/markdown_to_sanitized_html.rs:4`). `blob:` would need bytes over IPC + `URL.createObjectURL` lifecycle for no security gain.

## Sources
1. [OpenAI — Images and vision](https://developers.openai.com/api/docs/guides/images-vision)
2. [Anthropic — Vision](https://platform.claude.com/docs/en/build-with-claude/vision)
3. [Gemini — OpenAI compatibility](https://ai.google.dev/gemini-api/docs/openai)
4. [OpenRouter — Image generation models tutorial (error explained)](https://openrouter.ai/blog/tutorials/image-generation-models/)
5. [Ollama — OpenAI compatibility](https://docs.ollama.com/api/openai-compatibility.md), [llama-stack commit (no URL images in Ollama)](https://git.kvant.cloud/phoenix-oss/llama-stack-mirror/commit/65c4ffca28ca8203b46561ddd5aaabb6b36752e4)
6. [LM Studio bug tracker #362](https://github.com/lmstudio-ai/lmstudio-bug-tracker/issues/362), [#625](https://github.com/lmstudio-ai/lmstudio-bug-tracker/issues/625)
7. [APIYI — DeepSeek v4 flash vision](https://docs.apiyi.com/en/api-capabilities/deepseek-v4-flash-vision/overview), [Better Stack — DeepSeek vision API](https://betterstack.com/community/guides/ai/deepseek-vision-api/)
8. [OpenAI community — image_url is only supported by certain models](https://community.openai.com/t/image-url-is-only-supported-by-certain-models/966851)

## Unresolved
- Exact Ollama and DeepSeek error wordings are unverified → confirm in the real-app check (phase 5) and add the observed body as a test fixture.
