# jixo-browser 项目指令

> 本文件是项目级指令，补充（不覆盖）全局规则。
> 本仓是 BioforestChain/`dweb_browser` `next/kmp`（`c3ea988e886b1944ade56017cb9bfc6a48862033`，MIT）的 Rust 原生重构实现，目标是演进为 `NSH UI + dweb-core + engine adapters` 跨平台 DWeb 浏览器架构。

## 原则：一切任务用 OpenSpec 履行

任何代码或架构变更都必须以 OpenSpec change 履行：先建立 change（`proposal.md`、`design.md`、`tasks.md` 与 `specs/` 增量，或纯重构/文档变更标注 `skip_specs: true`），经 `openspec validate <change> --strict` 校验后再实施，并按 change 任务清单验收。禁止跳过规格轨迹直接修改核心行为。

- 已完成的 change 需在验收通过后执行校验与归档，每次验收通过的 change 单独提交。
- OpenSpec 根目录在 `openspec/`，遵循 `openspec/config.yaml` 的 `spec-driven` schema。

## 原则：禁止写文档和注释

- 除本文件、`openspec/` 与 `.agents/` 下的代理工具文档外，禁止在仓库中新增或保留文档、README、说明、设计稿、验收报告或调研记录。
- 禁止在源码、脚本、配置、测试和模板中编写注释，包括行注释、块注释与文档注释；行为约束通过清晰的命名、类型、断言和测试表达。
- `openspec/` 仅保留 OpenSpec change、规格与校验所需文件，`.agents/` 仅保留代理工具文档；提交信息用于记录变更意图、验证结果和必要背景。

## 原则：架构分层与多引擎边界（`NSH UI + dweb-core + engine adapters`）

- **NSH 只承载跨平台原生 UI 壳层，不替代 DWebEngine**：标签栏、地址栏、菜单、桌面与管理界面归 UI 壳层；网页内核语义、自定义 HTTPS 资源、Profile、Document-start、异步 JS、MessagePort 与下载控制由引擎接口与适配器承载。
- **平台无关语义沉淀在 Core 层**：Module ID、安装包校验与资源、Profile 命名与目录策略、导航与 DWeb 路由、文档代数、JS 契约、MessagePort 协议、本地资源与安全策略、书签/历史/下载存储必须在无平台/无引擎依赖的 Rust 核心中维护并配备确定性单元测试。
- **引擎接口层（`engine`）定义统一契约与运行时能力**：使用显式 `EngineCapabilities` 描述能力基线与可选能力；禁止 UI 或 Core 凭平台名称推断能力，也禁止把 CEF、WebView2、WKWebView、Android WebView 或 WebKitGTK 内部类型泄漏到 UI / Core 契约中。
- **平台适配器独立且薄**：CEF 继续作为 macOS/Windows 桌面完整能力基线；macOS 与 Windows 的 CEF 适配层应共享引擎核心与适配器逻辑，避免复制粘贴式漂移；后续按阶段接入 NSH 壳、WebView2、Android WebView（AndroidX WebKit 特性探测与降级）、WKWebView（loopback HTTPS + BlobRef）与共享内存。

## 原则：工具链、构建与回归基线

- **锁定工具链与共享对象存储**：保持 `rust-toolchain.toml` 指定的 nightly 版本及 `.cargo/config.toml` 的 `shared-object-storage = true`，打包与检查使用 `--locked`。
- **CEF 与平台 ABI 安全约束**：
  - 保留官方校验和固定的 CEF archive 与 API hash 校验（`MAC_CEF_API_HASH` / `WINDOWS_CEF_API_HASH`）。
  - 严格遵守 CEF 线程模型：所有 CEF Views、窗口和 Shell 状态留在 CEF UI 线程；IO 线程只访问不可变配置与同步化的共享状态；禁止在可能重入 CEF/AppKit/Win32 回调期间持有 `RefCell` 借用。
  - 绝不向普通网页暴露调试端口、未授权本地文件路径或跨 Profile/跨文档句柄。
- **最小验证门槛**：
  - 所有变更必须通过 `cargo fmt --all --check`、`cargo test --locked`、`cargo clippy --locked --all-targets -- -D warnings` 及 `openspec validate --all --strict`。
  - 涉及 macOS / Windows CEF 宿主代码时，应尽可能执行对应目标的 `cargo check --locked --all-targets --target <triple>` 交叉检查，并在具备对应平台运行环境时执行既有 CEF 验收脚本作为回归基线。
  - 如实报告本机已执行与因平台/SDK 限制未执行的检查项，严禁伪造跨平台运行验收结论。
