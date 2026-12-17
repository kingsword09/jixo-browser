# RFC 提案：PLAOC 应用间 IPC Broker、共享内存与零拷贝通道

- 状态：Proposed
- 关联 Issue：[kingsword09/jixo-browser#1](https://github.com/kingsword09/jixo-browser/issues/1)
- 适用项目：`fde2e-browser`，后续名称迁移为 `jixo-browser`
- 讨论范围：PLAOC 应用之间的控制消息、二进制数据、流式传输和共享内存

## 摘要

PLAOC 应用需要在独立的 CEF Renderer、独立的窗口和独立的 Profile 之间进行安全通信。当前 DWebView MessagePort 适合小型文本和兼容性消息，但二进制消息会经过 Base64、JSON 和 DevTools JSON 边界，无法承担大文件、媒体、模型和高频帧传输。

本 RFC 提议引入 Rust IPC Broker，把通信分成控制面和数据面。控制面负责身份、权限、请求响应、事件和生命周期。数据面根据负载选择紧凑消息、BlobRef、共享文件映射或共享内存 Ring Buffer。应用默认只能获得受权限和租约约束的 capability，不能直接访问另一个应用的 CEF 对象、文件路径或共享内存地址。

## 目标

- 支持 PLAOC 应用之间的 request/response、事件和取消。
- 让应用身份绑定模块 ID、安装包哈希、Profile 和文档代数。
- 小消息避免 Base64 和不必要的 DevTools JSON 往返。
- 大对象通过描述符传递，Broker 不复制完整内容。
- 支持文件、图片、视频、下载任务和模型数据的流式访问。
- 为高频媒体数据保留共享内存 Ring Buffer 扩展点。
- 在 CEF、WebView2、WKWebView 和 Android WebView 上保持同一套 Broker 协议和权限语义。
- 提供明确的大小限制、背压、超时、撤销和崩溃回收规则。
- 保留现有 DWebView MessagePort 作为页面兼容接口，并逐步迁移其大数据路径。

## 非目标

- 第一阶段不定制 Chromium 或维护独立的 Blink 分支。
- 第一阶段不承诺 JavaScript 层对所有 CEF 进程边界严格零拷贝。
- 不允许应用绕过 Broker 直接交换 CEF Browser、V8、窗口或原生指针。
- 不把共享内存作为默认的通用 RPC 载荷。

## 架构

```text
PLAOC A Renderer
      │ 受限 JS API / CEF 原生消息
      ▼
Rust IPC Broker
      │ 身份、权限、路由、流控、租约
      ├── PLAOC B Renderer
      ├── Blob Store / 文件映射
      └── Shared-memory Ring Buffer
```

Broker 位于 Rust Browser Process。每个连接绑定以下上下文：

```text
sender_module_id
sender_install_hash
sender_profile_id
sender_document_generation
receiver_module_id
service_name
capability_id
```

窗口关闭、文档导航、Profile 销毁、应用卸载和安装包升级都会使旧连接失效。仅凭模块 ID 不能复用旧连接。

## API 草案

页面 API 只暴露 capability 受限的对象：

```js
const channel = await dweb.ipc.open({
  target: "photos.demo.dweb",
  service: "media.read"
})

const metadata = await channel.request("getMetadata", { id: "asset-123" })
const stream = await channel.openStream("read", { id: "asset-123" })
await stream.pipeTo(destination)
await channel.close()
```

取消使用 `AbortSignal`。事件使用独立的订阅句柄。句柄不能跨文档、跨 Profile 或跨安装包代数转移。

控制帧建议使用版本化的紧凑结构：

```rust
#[repr(C)]
struct IpcEnvelope {
    version: u16,
    kind: u16,
    flags: u32,
    request_id: u128,
    channel_id: u128,
    sequence: u64,
    payload_len: u64,
}
```

具体编码可以使用 CBOR 或版本化二进制编码。协议必须拒绝未知版本、超大长度、重复序号和不属于当前连接的句柄。

## 传输分层

| 场景 | 首选传输 | 说明 |
| --- | --- | --- |
| 小型 RPC、状态和错误 | CEF 原生进程消息 + 紧凑编码 | 保持可调试，限制在小载荷 |
| 小型二进制 | transferable ArrayBuffer 或 CEF BinaryValue | 允许有限复制，不走 Base64 |
| 大文件和普通媒体 | BlobRef + 文件映射或 `dweb-ipc://blob` | Broker 只传递描述符和租约 |
| 长时间流 | BlobRef + ReadableStream | 支持 Range、取消和背压 |
| 高频音视频帧 | 共享内存 Ring Buffer | 固定槽位、序号和丢帧策略 |
| GPU/IOSurface 资源 | 后续原生扩展 | 需要单独的 macOS 资源句柄设计 |

## 跨 WebView 引擎适配

Broker 协议位于 WebView 之上。每个引擎只实现一个薄适配器，把引擎的页面桥接能力映射到统一的 `open`、`request`、`event`、`openStream`、`cancel` 和 `release` 操作。Rust 负责协议、权限、租约、路由和数据段。Windows、Apple 和 Android 的少量原生代码只负责创建 WebView、注册消息回调、传递平台句柄和切回 UI 线程。

| 引擎 | 控制消息 | 大数据和共享内存 | 方案结论 |
| --- | --- | --- | --- |
| CEF | Renderer 扩展、CEF 原生进程消息 | `CefSharedMemoryRegion` 可在 CEF 消息侧读取，V8 backing store 需要单独验证 | 当前主实现，先做控制面和 BlobRef |
| WebView2 | `chrome.webview.postMessage`、`WebMessageReceived`、`postMessageWithAdditionalObjects` | `CoreWebView2SharedBuffer`、`PostSharedBufferToScript`、`sharedbufferreceived` 和 `releaseBuffer` | 原生共享缓冲能力最完整，可作为共享内存参考实现 |
| WKWebView | `WKScriptMessageHandler`、`WKScriptMessageHandlerWithReply`、`WKUserContentController` | 系统公开页面桥没有 WebView2 同类的共享 ArrayBuffer API。使用自定义 URL scheme、增量 `Data` 回调和 App Group/文件映射作为数据面 | 控制面稳定，大数据走 BlobRef，严格 JS 零拷贝暂不承诺 |
| Android WebView | `WebMessagePort`、`WebViewCompat`、`WebMessageCompat`、允许来源的 WebMessageListener | AndroidX 可选支持 ArrayBuffer，但 API 以 `byte[]` 交换。`android.os.SharedMemory` 可在原生进程间 mmap 和传递文件描述符，仍需自定义 JS 适配 | 默认 BlobRef，ArrayBuffer 作为能力探测后的中等载荷路径 |

### CEF

CEF 是当前实现的主路径。现有 DWebView MessagePort 继续提供页面兼容能力。新的 Broker 适配器应把小控制消息放到 CEF 的进程消息或 Renderer 扩展，不再把大二进制编码成 Base64 JSON。CEF 公开的 `CefProcessMessage` 同时支持参数列表和共享内存区域读取，但消息不能同时持有两种表示，且公开头文件没有通用的共享内存消息构造函数。因此共享内存阶段需要以实际 CEF 版本和 Rust binding 为准。

### WebView2

WebView2 的控制面使用 `chrome.webview.postMessage` 和 `WebMessageReceived`。消息可使用 JSON 或字符串，页面也可以使用 `postMessageWithAdditionalObjects` 传递 WebView2 支持的附加对象。大数据优先使用 `CoreWebView2SharedBuffer`。宿主通过 `PostSharedBufferToScript` 发布只读或读写权限，页面从 `sharedbufferreceived` 事件的 `getBuffer()` 取得 ArrayBuffer，消费完后调用 `chrome.webview.releaseBuffer()`。

WebView2 共享缓冲区本质上是宿主可控的共享资源。Broker 仍需在共享缓冲区之外维护 capability、租约、目标来源和释放状态。只读缓冲区必须默认使用，避免不可信页面修改共享内容。适配器需要按 WebView2 Runtime 版本探测 `PostSharedBufferToScript` 和附加对象能力，未支持时自动降级到 BlobRef。

### WKWebView

WKWebView 控制面使用 `WKUserContentController` 注册的 `WKScriptMessageHandler`。需要同步回复时使用 `WKScriptMessageHandlerWithReply`。消息 body 经过 Objective-C/Swift 可桥接类型传递，Rust 适配器应使用稳定的二进制信封或 JSON 控制字段，并在原生侧校验来源 frame、content world、模块身份和文档代数。

WKWebView 没有 WebView2 `sharedbufferreceived` 这类公开页面共享缓冲 API。大数据采用 `BlobRef` 和自定义 URL scheme。`WKURLSchemeHandler` 可以多次调用 `WKURLSchemeTask.didReceive(Data)` 增量发送资源，Broker 负责 Range、租约和取消。原生侧可以使用 mmap 或 App Group 文件映射减少 Rust 与平台层复制，但页面拿到 `Data`、Fetch body 或 ArrayBuffer 时仍可能发生一次 WebKit 边界复制。严格 JavaScript 零拷贝需要另行验证 WebKit 私有实现，不能作为公共 API 依赖。

WK 的脚本注入应放在专用 `WKContentWorld`，不要把 Broker 的内部对象写入页面的普通全局环境。每次导航都会生成新的文档代数，旧消息处理器和 BlobRef 必须失效。

### Android WebView

Android API 23 起提供 `WebMessagePort`。AndroidX WebKit 的 `WebViewCompat` 和 `WebMessageCompat` 可以在运行时探测 `POST_WEB_MESSAGE`、`CREATE_WEB_MESSAGE_CHANNEL`、`WEB_MESSAGE_LISTENER` 和 `WEB_MESSAGE_ARRAY_BUFFER`。ArrayBuffer 能力存在时，应用可以发送或接收 ArrayBuffer，但公开 API 的宿主表示是 `byte[]`，不能据此宣称跨进程零拷贝。没有该能力时，控制面使用字符串编码，数据面直接降级到 BlobRef。

Android 原生侧可以使用 `android.os.SharedMemory` 创建、映射、设置只读保护并通过 Parcelable 或文件描述符交给其他原生进程。这个共享段不能直接被普通 WebView JavaScript 读取。要让页面消费它，必须增加受权限控制的 JNI/WebView 适配器，或让页面通过内部 Blob URL/Range 资源读取。默认采用 BlobRef，只有媒体和高频数据基准证明必要时才启用 SharedMemory Ring Buffer。

### 统一适配器接口

Rust 核心不直接依赖任何一个 WebView SDK。平台适配器实现等价于以下接口：

```rust
trait WebViewIpcAdapter {
    fn send_control(&self, envelope: &[u8]) -> Result<(), IpcError>;
    fn publish_blob(&self, descriptor: BlobDescriptor) -> Result<(), IpcError>;
    fn revoke_document(&self, generation: u64);
    fn capabilities(&self) -> EngineCapabilities;
}
```

`EngineCapabilities` 至少包含 `control_message`、`transferable_ports`、`array_buffer_message`、`shared_buffer_to_js`、`custom_scheme_stream` 和 `native_handle_transfer`。能力是运行时事实，不能只按操作系统名称推断。协议协商结果写入诊断报告，便于比较 CEF、WebView2、WKWebView 和 Android WebView 的实际性能。

CEF 的 `CefProcessMessage` 公开接口提供参数列表和 `CefSharedMemoryRegion` 读取入口，但参数列表和共享内存区域是互斥表示，公开头文件没有一个通用的 `SetSharedMemoryRegion` 构造入口。因此第一版不应假定 Rust 可以直接构造任意 CEF 共享内存消息，而应先实现小控制消息和独立 BlobRef 数据面。

## BlobRef

```rust
struct BlobRef {
    segment_id: u128,
    offset: u64,
    length: u64,
    generation: u64,
    checksum: [u8; 32],
    content_type: String,
}
```

Blob 必须遵守以下生命周期：

```text
ALLOC → WRITE → COMMIT → SEND_DESCRIPTOR → READ → RELEASE
```

提交后默认只读。接收方只得到有时限的访问令牌。令牌过期、连接关闭、应用崩溃或 Profile 销毁时，Broker 回收段。BlobRef 不包含宿主机绝对路径。

## 共享内存 Ring Buffer

高频数据使用单生产者单消费者 Ring Buffer。每个槽位包含序号、长度、标志和对齐后的载荷。实现必须：

- 使用 Acquire/Release 原子操作。
- 按缓存行对齐控制字段，减少伪共享。
- 为每个方向设置最大在途字节数。
- 提供阻塞、拒绝和丢弃旧帧三种策略。
- 使用 generation 防止槽位复用造成 ABA 问题。
- 在消费者超时或 Renderer 崩溃后回收整个段。

“零拷贝”在本 RFC 中分两级。Broker 到共享段之间可以做到零复制。共享段映射到 JavaScript `ArrayBuffer` 是否能做到严格零复制，需要实际验证 CEF 版本、V8 backing store 和 Sandbox 配置。CEF 的 V8 backing store 可以让 `ArrayBuffer` 使用已有分配，但它不能自动解决跨 Renderer 的句柄传递和生命周期问题。

## 背压和配额

每条连接至少携带：

```text
max_message_size
max_inflight_bytes
max_inflight_requests
credit_bytes
deadline
```

发送方消耗 credit，接收方释放 Blob 或确认消费后归还 credit。超限请求必须失败并给出稳定错误码。事件通道需要序号，允许按通道丢帧，但 RPC 响应必须保持 request ID 关联。

## 权限和安全

Manifest 可以声明：

```json
{
  "dweb_permissions": [
    "ipc:photos.demo.dweb:media.read",
    "ipc:editor.demo.dweb:document.write"
  ]
}
```

权限至少区分 `discover`、`connect`、`request`、`stream`、`shared-memory` 和 `write`。共享内存权限单独控制，默认关闭。Capability Token 至少绑定发送方、接收方、服务、权限、Profile、文档代数和过期时间。

IPC 错误不能泄露未授权应用是否安装、文件绝对路径或其他 Profile 的存在性。跨应用请求应使用稳定的错误类别，不把内部 Rust 或 CEF 错误原样暴露给页面。

## 分阶段实施

### 阶段一：Broker 和小消息

- Rust Broker、连接表和 capability。
- 应用身份与权限校验。
- request/response、事件、取消和超时。
- CEF 原生控制消息适配。
- 保留现有 MessagePort 兼容路径。

### 阶段二：BlobRef 和流

- 不可变数据段和租约。
- `dweb-ipc://blob/<token>` 或等价内部资源协议。
- Range、ReadableStream、取消和释放。
- 文件、媒体和下载验收。

### 阶段三：共享内存和高频数据

- Rust 原生端到端 Ring Buffer 测试。
- Browser Process 到 Renderer Process 适配。
- CEF 版本和 V8 Sandbox 实测。
- 音视频帧、丢帧、恢复和崩溃回收验收。

每个引擎都必须先完成控制面和 BlobRef 验收，再单独启用共享缓冲能力。WebView2 可以优先验证原生 SharedBuffer，CEF 验证 CEF ProcessMessage/Renderer 扩展，WKWebView 验证自定义 scheme 流，Android WebView 验证 WebMessageCompat 特性探测和 SharedMemory 原生通道。

## 验收指标

每个阶段都应记录：

- P50、P95、P99 请求延迟。
- 1 KiB、64 KiB、1 MiB、16 MiB、256 MiB 载荷的吞吐。
- CPU 时间、分配次数、峰值 RSS 和在途内存。
- Base64 路径、MessagePort 路径、BlobRef 路径和共享内存路径的对照。
- 应用关闭、页面导航、Profile 切换、卸载和 Renderer 崩溃后的资源回收。
- 未授权访问、重复释放、过期句柄、序号回退和超额发送的拒绝结果。

## 备选方案

### 继续使用 MessagePort 和 JSON

实现成本最低，但 Base64 膨胀、JSON 解析和多次复制会限制大数据吞吐。适合作为兼容层，不适合作为主数据面。

### 通过本地 HTTP 或 WebSocket

跨语言简单，调试方便，但会引入 socket、协议解析和潜在网络暴露。可以作为 Blob 下载兼容入口，不能替代受权限控制的 Broker。

### 每个 PLAOC 应用独立本地服务

边界清晰，但服务发现、权限、生命周期和进程数量成本更高。适合需要独立后台生命周期的应用，暂不作为默认方案。

### 定制 CEF 或 Chromium

可以实现更深的 Renderer 级共享内存和 V8 集成，但升级、签名、架构支持和安全维护成本最高。只有媒体或计算基准证明 BlobRef 不足时才考虑。

## 未决问题

1. PLAOC Manifest 的 IPC 权限字段是否沿用现有 `dweb_permissions`，还是增加版本化的 `ipc` 对象。
2. 是否允许应用后台持有 IPC 连接，以及后台连接的电量和内存上限。
3. macOS arm64 上是否采用 IOSurface 或 Metal 资源作为视频帧载荷。
4. CEF Sandbox 开启时是否可以稳定地把共享段映射为 V8 ArrayBuffer。
5. 是否需要跨应用的可靠事件日志，还是只提供在线事件和序号检测。
6. 各平台的最小支持版本和运行时能力矩阵如何冻结，尤其是 WebView2 Runtime、WKWebView 系统版本和 AndroidX WebKit 版本。

## 参考资料

- [CEF 156 CefProcessMessage](https://cef-builds.spotifycdn.com/docs/156.0/classCefProcessMessage.html)
- [CEF CefSharedMemoryRegion header](https://github.com/chromiumembedded/cef/blob/master/include/cef_shared_memory_region.h)
- [CEF CefProcessMessage header](https://github.com/chromiumembedded/cef/blob/master/include/cef_process_message.h)
- [CEF V8 ArrayBuffer and backing store](https://github.com/chromiumembedded/cef/blob/master/include/cef_v8.h)
- [WebView2 shared buffer and web message API](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/winrt/microsoft_web_webview2_core/corewebview2)
- [WKScriptMessageHandlerWithReply](https://developer.apple.com/documentation/webkit/wkscriptmessagehandlerwithreply)
- [WKURLSchemeTask](https://developer.apple.com/documentation/webkit/wkurlschemetask)
- [AndroidX WebMessageCompat](https://developer.android.com/reference/androidx/webkit/WebMessageCompat)
- [AndroidX WebViewCompat](https://developer.android.com/reference/androidx/webkit/WebViewCompat)
- [Android SharedMemory](https://developer.android.com/reference/android/os/SharedMemory)
- [本仓库现有 DWebView MessagePort 规范](https://github.com/kingsword09/jixo-browser/blob/main/openspec/specs/dwebview-message-ports/spec.md)
