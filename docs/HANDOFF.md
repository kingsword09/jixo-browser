# Fde2e Browser 开发交接

本文档是当前 Intel macOS x64 阶段的交接基线。后续工作先迁移到 macOS arm64 设备，再进行项目名称迁移。两个阶段保持独立提交和独立验收，避免架构变化、Bundle 标识变化和功能变化同时发生。

## 交接基线

- 仓库目录：`/Users/ui06/code/fde2e-browser`
- 当前实现：Rust nightly、官方 CEF、macOS AppKit 原生窗口和原生浮动任务栏
- Rust 工具链：`nightly-2026-12-14`
- Cargo 不稳定特性：`shared-object-storage = true`
- 当前验收目标：Intel macOS x64，macOS 13 或更高版本
- 已完成 change：`add-floating-app-taskbar`
- 已提交版本：`7766288 Replace web dock with native floating macOS taskbar`
- OpenSpec 归档：`openspec/changes/archive/2026-12-17-add-floating-app-taskbar`

## 本阶段已交付

1. 用 AppKit 原生浮动任务栏替换桌面网页底部 Dock 和网页运行列表。
2. 任务栏支持运行窗口切换、显示桌面、恢复工作区、拖动、贴边、收起和展开。
3. Desk、Browser、JMM 和 PLAOC 窗口使用全尺寸透明标题栏。
4. Browser、JMM 和 PLAOC 标题栏提供可访问的应用设置按钮，并按原生窗口绑定模块身份。
5. 应用设置入口已连接到原生设置面板。当前面板提供应用名称、模块 ID、窗口和存储权限说明，后续可以替换成真正的设置表单。
6. 桌面不再预留网页 Dock 的布局行，目录中的每个应用只渲染一次。
7. Rust nightly 和 Cargo shared object storage 已写入仓库配置，包装脚本会定位固定 nightly。

## Intel macOS 验收结果

以下流程在 Intel macOS x64 的本地签名构建上完成。完整输出保存在本机 `.cache/final-product.log`，该目录不纳入版本控制。

| 流程 | 结果 |
| --- | --- |
| `cargo fmt --all --check` | 通过 |
| `cargo clippy --locked --all-targets -- -D warnings` | 通过 |
| 官方 CEF 156.0.35 打包和深度签名校验 | 通过 |
| 普通 Bundle、PLAOC Bundle、已安装 Bundle | 通过 |
| smoke、modules、routes、profiles、javascript、navigation | 通过 |
| 普通安装管理和原生文件选择 | 通过 |
| 桌面搜索、独立窗口、任务栏、工作区、最小化、恢复、全屏、关闭 | 通过 |
| 标题栏透明度和四个应用设置按钮 | 通过 |
| 原生标题栏辅助拖动脚本 | 本轮被 macOS 辅助功能事件状态拒绝，未判定为产品通过 |

原生拖动脚本的失败信息是 `Native drag rejected. Target or mouse state changed.`。重新验收前，需要保持桌面解锁、授予终端或测试进程辅助功能和鼠标事件权限，并确认鼠标没有按键或修饰键状态。核心窗口流程已经在 `test-windows-macos.py` 中通过程序化移动和边界校验。

## 下一阶段一：macOS arm64 验收

下一位开发者应在 Apple Silicon macOS 设备上建立独立工作副本。当前代码明确限制在 x86_64，arm64 不能直接执行完整构建。迁移顺序如下。

### 1. 先建立 arm64 编译目标

- 将 `src/main.rs`、`src/mac.rs`、`src/bin/helper.rs` 及相关 `cfg` 从只匹配 `target_arch = "x86_64"` 改为 macOS arm64 可用的条件。
- 将 `Cargo.toml` 的 macOS CEF、AppKit 和 Foundation 依赖条件拆成 macOS 通用或分别覆盖 `x86_64` 与 `aarch64` 的目标段。
- 保持 Intel 目标仍能编译，先用 `cargo check --locked --all-targets --target x86_64-apple-darwin` 和 `cargo check --locked --all-targets --target aarch64-apple-darwin` 做交叉检查。
- 保留 `rust-toolchain.toml` 的 nightly 日期和 `.cargo/config.toml` 的 shared object storage 设置。

### 2. 接入官方 CEF arm64 包

- 从官方 CEF 构建源选择与当前 Chromium/CEF 版本一致的 macOS arm64 Client archive。
- 在 `scripts/package-macos.sh` 中按 `uname -m` 选择 `aarch64-apple-darwin` 和 arm64 CEF archive，分别记录 SHA-256。禁止复用 Intel archive。
- 打包后检查主程序、CEF framework、所有 helper 的架构：

  ```sh
  file "dist/Fde2e Browser.app/Contents/MacOS/Fde2e Browser"
  file "dist/Fde2e Browser.app/Contents/Frameworks/Chromium Embedded Framework.framework/Chromium Embedded Framework"
  lipo -info "dist/Fde2e Browser.app/Contents/MacOS/Fde2e Browser"
  codesign --verify --deep --strict "dist/Fde2e Browser.app"
  ```

- 记录 arm64 包的下载地址、版本、SHA-256、应用包大小、CEF framework 大小和启动进程数量。

### 3. 迁移验收脚本

- 将 `scripts/test-bundle-macos.py`、`scripts/smoke-macos.py`、`scripts/test-manager-macos.py`、`scripts/test-windows-macos.py` 和 `scripts/test-drag-macos.py` 的 x86_64 硬编码改为运行时架构检查。
- 性能脚本中的架构字段保留实际值，不要把 arm64 结果写入 Intel 报告。
- 在 arm64 设备上完整运行：

  ```sh
  cargo fmt --all --check
  cargo check --locked --all-targets
  cargo clippy --locked --all-targets -- -D warnings
  cargo test --locked --lib
  ./scripts/package-macos.sh
  ./scripts/test-bundle-macos.py
  ./scripts/test-bundle-macos.py --plaoc
  ./scripts/test-bundle-macos.py --installed
  ./scripts/test-bundle-macos.py --installed --plaoc
  ./scripts/smoke-macos.py
  for test in modules routes profiles javascript navigation; do ./scripts/smoke-macos.py --"$test"; done
  ./scripts/test-manager-macos.py
  ./scripts/test-manager-macos.py --native
  ./scripts/test-windows-macos.py
  ./scripts/test-drag-macos.py
  ```

- 新建 `docs/macos-arm64-acceptance.md`，记录设备型号、macOS 版本、CEF 版本、构建架构、窗口流程、WebGPU/HTML5 测试、CPU、内存、启动时间和包体积。
- Intel 和 arm64 的性能数据分开保存，不用跨架构直接比较绝对数值。比较时同时记录测试页面、显示器刷新率、减少动态效果和台前调度状态。

### 4. 建议的 OpenSpec change

使用独立 change，例如 `enable-macos-arm64-acceptance`。该 change 至少应覆盖 CEF arm64 包、Rust target、打包脚本、测试脚本、架构检查、arm64 验收报告和回归 Intel 验收。每个 change 完成后单独提交并归档。

## 下一阶段二：改名为 jixo-browser

名称迁移放在 arm64 功能验收之后，建议使用另一个 OpenSpec change，例如 `rename-project-to-jixo-browser`。改名时需要同时处理以下身份。

### 代码和构建身份

- `Cargo.toml` 的 package 名称改为 `jixo-browser`。
- 主二进制改为 `jixo-browser`，CEF helper 改为 `jixo-cef-helper`。
- macOS 应用包改为 `Jixo Browser.app`。
- 所有脚本、临时目录、日志前缀、Swift 辅助程序和 README 命令同步改名。
- 重新生成锁文件中由 package 名称产生的元数据，并重新验证 shared object storage。

### macOS 身份和数据迁移

- 先确定最终 Bundle ID。推荐使用 `org.jixo.browser`，但在正式改名 change 中必须明确是否需要兼容旧的 `org.fde2e.browser`。
- 如果 Bundle ID 改变，必须设计旧 profile、CEF 数据目录、浏览器库 SQLite、Keychain 项和已安装应用目录的迁移策略。
- 上游模块 ID，例如 `web.browser.dweb`、`jmm.browser.dweb` 和已安装 PLAOC 模块 ID，应保持不变。应用名称变化不应破坏 DWeb 路由。
- 旧版应用包和新版应用包不要在同一验收目录中复用临时 profile。先验证全新 profile，再验证升级 profile。

### 改名后的验收

- 重新运行完整 arm64 验收，不仅检查显示名称，还要检查 `Info.plist`、helper bundle、进程名、日志前缀、CEF 数据目录、快捷键和退出清理。
- 加入升级验收。旧 `Fde2e Browser` profile 在 `Jixo Browser` 首次启动后，书签、历史、下载记录、浏览器标签、已安装 PLAOC 目录和 CEF storage 应符合迁移设计。
- 重新生成性能报告和包体积报告。改名 change 不应悄悄改变 CEF 版本或编译优化选项。

## 已知限制和接手优先级

1. 当前源码和包装脚本只接受 Intel macOS x64。arm64 是下一阶段的首要工作。
2. 当前 PLAOC 标题栏使用通用系统图标和首字符回退。Manifest 的真实 `icons` 尚未接入原生标题栏。
3. 应用设置面板当前是绑定窗口的原生信息面板，还没有持久化设置表单。
4. Desk 使用透明全尺寸标题栏，但没有额外标题栏设置按钮。应用图标按钮只放在 Browser、JMM 和 PLAOC 窗口。
5. 原生任务栏的行为已通过窗口验收覆盖，尚未完成逐帧动画采样。历史网页 Dock 动画数字不能当作当前原生任务栏数据。
6. Intel 辅助拖动脚本本轮受本机辅助功能事件状态影响失败。交接验收必须重新执行并保存日志。
7. 当前 macOS 代码仍包含为 Stage Manager 和系统 Dock 缩略图保留的兼容路径，arm64 验收应分别记录台前调度开关状态。

## 交接完成条件

- [ ] arm64 CEF archive、SHA-256 和 Rust target 已提交。
- [ ] arm64 完整验收报告已提交，所有失败项有明确环境原因或修复提交。
- [ ] Intel 回归验收至少完成一次。
- [ ] `rename-project-to-jixo-browser` 已通过 OpenSpec 校验并单独提交。
- [ ] Bundle ID、profile、Keychain 和 CEF storage 迁移策略已评审。
- [ ] 改名后的 arm64 包通过完整启动、窗口、HTML5、WebGPU、PLAOC 和性能验收。
