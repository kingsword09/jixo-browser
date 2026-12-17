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

## 参考资料

- [CEF 156 CefProcessMessage](https://cef-builds.spotifycdn.com/docs/156.0/classCefProcessMessage.html)
- [CEF CefSharedMemoryRegion header](https://github.com/chromiumembedded/cef/blob/master/include/cef_shared_memory_region.h)
- [CEF CefProcessMessage header](https://github.com/chromiumembedded/cef/blob/master/include/cef_process_message.h)
- [CEF V8 ArrayBuffer and backing store](https://github.com/chromiumembedded/cef/blob/master/include/cef_v8.h)
- [本仓库现有 DWebView MessagePort 规范](https://github.com/kingsword09/jixo-browser/blob/main/openspec/specs/dwebview-message-ports/spec.md)
