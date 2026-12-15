# Intel Mac 浏览器兼容性实测

2026 年 12 月 15 日，在 macOS 13.7.8 x86_64 上使用本仓库 Rust 应用打出的 `Fde2e Browser.app`，框架版本为官方 CEF 156.0.35.0。主程序 SHA-256 前 16 位为 `5cc0a70a832ac012`。普通网页共做两轮，每轮为功能页、离线 HTML5test、WebGPU、带本地 TURN 的 WebRTC 单独启动应用，共八次。每次使用新目录并等待正常退出。两轮功能状态和 WebGPU 回读值一致。

[逐项结果、返回值及文件 SHA-256](evidence/macos-x64-cef-compatibility.json) · [两种内核的实施和对比顺序](../openspec/macos-parity.md#macos-engine-comparison-order)

## 功能结果

| 本地实测项目 | 每轮通过数 | 失败、缺失或超时 |
| --- | ---: | --- |
| HTML 和 CSS | 10 / 10 | 无 |
| 存储 | 6 / 6 | 无 |
| Worker 和 JavaScript | 9 / 9 | 无 |
| 网络 | 8 / 8 | 无 |
| 图形 | 5 / 5 | 无 |
| 媒体 | 8 / 14 | 4 项不支持，1 项解码失败，1 项连接超时 |
| 合计 | **46 / 52** | 两轮都是相同的 6 项 |

- H.264 MP4、H.264 加 AAC 的 MP4 及 HEVC MP4 均未能解码首帧。MSE 报告 H.264 fMP4 类型不支持。AAC 音频样本解码失败。依赖这些格式的网页仍有兼容性风险。
- VP8、VP9、AV1 视频，Ogg 和 WebM 中的 Opus 音频及 PCM WAV 均通过实际解码。
- 不使用 STUN 或 TURN 的同机 DataChannel 两次都在 ICE 建连时超时。独立补测中，两个对端强制使用本机认证 TURN，均收到了指定文本。该结果不计入 52 项，也不能推断公网、音视频通话或网络切换表现。
- 18 个单独探测的接口均可见，包括采集、定位、通知、剪贴板和设备访问。测试没有读取用户数据、申请真实设备权限或验证 DRM 播放。
- 离线 HTML5test 两轮均为 **579 / 588**。它采用上游特性检测和权重，不能代替媒体解码与连接断言。

## 在应用 HTTPS 地址上复测

用同一主程序在 `https://www.local.demo.dweb` 上各跑一次 [ZIP 预览](evidence/macos-x64-cef-plaoc-preview.json) 和 [已安装应用](evidence/macos-x64-cef-plaoc-installed.json)。后一份由 `@plaoc/cli 0.8.3` 打包，经更新安装后删除原始文件，再从数据库启动。每次在前台依次打开三个顶层文档，通过 Rust 读取测试结果，再核对关闭、重新打开、独立存储和正常退出。

| 环境 | 实际执行且通过的功能用例 | 未执行 | HTML5test | 可见接口 | WebGPU 回读 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 普通网页，两轮相同 | 46 / 52 | 0 | 579 / 588 | 18 / 18 | 4 / 4 |
| ZIP 预览 | 40 / 46 | 6 | 579 / 588 | 18 / 18 | 4 / 4 |
| PLAOC 安装后启动 | 40 / 46 | 6 | 579 / 588 | 18 / 18 | 4 / 4 |

静态前端没有动态服务端。两种包都跳过二进制 POST 回显、表单文件上传、需要服务端等待确认的分块响应、EventSource、WebSocket 回显和跨域 CORS 允许与拒绝。普通网页上的本机 HTTP 服务覆盖这六项。两种包均实测了 AbortController 立即取消、分段读取及媒体解码。46 个共同用例的状态逐项相同，失败或超时项均在上表的媒体组。TURN 补测仅在普通网页上执行。

两种应用还分别验证了五种外部跳转。普通链接、新窗口、DWeb 浏览器链接、地址栏输入和新窗口中的 DWeb 链接都在普通浏览器档案打开。每次均检查目标页存储、无脚本打开者、编码后的查询参数与片段，并核对本机服务实际收到的五次访问。同源弹窗保留应用档案，脚本自动跨站和陌生 DWeb 目标均没能替换主文档。

三个环境的 425 个计分器字段现在逐一相同。此前 `86cfdfa` 中两个应用场景为 576/588，唯一差异 `security.csp10` 需要加载同源 iframe。应用资源此前禁止所有祖先嵌入。现在仅允许同源祖先，复测回到 579/588。独立测试还确认同源子页面能读取已有存储并发送消息，通过不透明来源的沙箱祖先嵌入时应用脚本没有执行。安装管理页仍禁止嵌入。

## WebGPU 专项

两个普通网页和两个应用页面均取得 AMD GCN 4 适配器和设备，`isFallbackAdapter` 为 `false`。未添加 GPU 强制开启开关。下表均为实际提交命令后的回读值。

| 操作 | 四次结果 |
| --- | --- |
| 缓冲区复制、映射与回读 | `[42]` |
| WGSL 计算着色器 | `[42, 44, 46, 48]` |
| Canvas 三角形中心像素 | RGBA `[255, 0, 0, 255]` |
| Worker 中的 OffscreenCanvas | RGBA `[0, 255, 0, 255]` |

适配器枚举到 timestamp-query、shader-f16、subgroups 和 BC 压缩。没有枚举到 ETC2 和 ASTC。扩展只检查枚举值。尚未运行完整 WebGPU CTS 和 Web Platform Tests。

## 复跑方式

在 Mac 桌面保持可见时执行以下命令。Python 需要 3.11 或更高版本。基础三组用例无需外网或第三方测试服务。

```sh
./scripts/package-macos.sh
./scripts/probe-macos.py --rounds 2 --out dist/compatibility.json
./scripts/test-bundle-macos.py --engine-out dist/preview.json
./scripts/test-bundle-macos.py --installed --plaoc --engine-out dist/installed.json
```

上面最后一条命令需要已安装的 `plaoc`。每次使用临时目录，发布的 JSON 包含宿主、CEF、探针、运行器和各自压缩包的哈希。

可选的中继补测使用 UDP 环回地址上运行的认证 TURN 测试服务。此次使用 Pion TURN v4.1.3，监听并中继至 127.0.0.1，只允许环回客户端和对端。使用独立的测试用户名 `probe` 和口令 `local-fixture`。运行时追加 `--turn-port` 和服务端口。没有指定端口时，报告中没有 `turn` 项。原始 WebRTC 用例始终不使用中继。

运行器接收应用路径作为第一个位置参数，从 Info.plist 读取实际可执行文件名。每次生成独立的本机地址和临时档案。测试页通过另一端口验证跨域响应，上传结果后再等待两个动画帧以触发正常退出。启动失败、结果不全、页面不可见或退出异常会使运行器失败。单个 API 失败时保留错误详情。复测前后应核对 JSON 里的应用和夹具哈希及实测系统版本。

## 样本来源和后续对照

功能页、WebGPU 页与本地生成的音视频样本沿用本机 WebView 调研的用例。离线计分使用 [niutech/html5test 4b6f655](https://github.com/niutech/html5test/tree/4b6f655486fd909c5d70e785656b3f142249ed20) 的桌面检测、计分代码和本地资源，保留了 [MIT 许可](../scripts/probes/html5test/LICENSE)，清理了行尾空格。离线模式跳过在线 UA 识别与设备名单。

先完成官方 CEF 产品版验收，再构建独立的 Rust WKWebView 版。届时两者使用同一份测试页、媒体样本、临时档案策略及流程，在同一台机器交替复跑。当前没有 WKWebView 产品版实测值。早期 Wry 和 cefclient 样机结果不能填入产品对比表。
