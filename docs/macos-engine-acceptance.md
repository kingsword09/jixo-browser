# Intel Mac 浏览器兼容性实测

2026 年 12 月 15 日，在 macOS 13.7.8 x86_64 上使用本仓库 Rust 应用 `1a504cf` 打出的 `Fde2e Browser.app`，框架版本为官方 CEF 156.0.35.0。共做两轮，每轮为功能页、离线 HTML5test、WebGPU、带本地 TURN 的 WebRTC 单独启动应用，共八次。每次使用新目录并等待正常退出。两轮功能状态和 WebGPU 回读值一致。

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

## WebGPU 专项

两次均取得 AMD GCN 4 适配器和设备，`isFallbackAdapter` 为 `false`。未添加 GPU 强制开启开关。下表均为实际提交命令后的回读值。

| 操作 | 两轮结果 |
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
```

可选的中继补测使用 UDP 环回地址上运行的认证 TURN 测试服务。此次使用 Pion TURN v4.1.3，监听并中继至 127.0.0.1，只允许环回客户端和对端。使用独立的测试用户名 `probe` 和口令 `local-fixture`。运行时追加 `--turn-port` 和服务端口。没有指定端口时，报告中没有 `turn` 项。原始 WebRTC 用例始终不使用中继。

运行器接收应用路径作为第一个位置参数，从 Info.plist 读取实际可执行文件名。每次生成独立的本机地址和临时档案。测试页通过另一端口验证跨域响应，上传结果后再等待两个动画帧以触发正常退出。启动失败、结果不全、页面不可见或退出异常会使运行器失败。单个 API 失败时保留错误详情。复测前后应核对 JSON 里的应用和夹具哈希及实测系统版本。

## 样本来源和后续对照

功能页、WebGPU 页与本地生成的音视频样本沿用本机 WebView 调研的用例。离线计分使用 [niutech/html5test 4b6f655](https://github.com/niutech/html5test/tree/4b6f655486fd909c5d70e785656b3f142249ed20) 的桌面检测、计分代码和本地资源，保留了 [MIT 许可](../scripts/probes/html5test/LICENSE)，清理了行尾空格。离线模式跳过在线 UA 识别与设备名单。

先完成官方 CEF 产品版验收，再构建独立的 Rust WKWebView 版。届时两者使用同一份测试页、媒体样本、临时档案策略及流程，在同一台机器交替复跑。当前没有 WKWebView 产品版实测值。早期 Wry 和 cefclient 样机结果不能填入产品对比表。
