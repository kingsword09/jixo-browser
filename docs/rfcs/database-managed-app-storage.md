# RFC 提案：PLAOC 应用从文件系统管理迁移到数据库管理

- 状态：Proposed
- 关联 Issue：待创建，基于 [BioforestChain/dweb_browser#230](https://github.com/BioforestChain/dweb_browser/issues/230)
- 适用项目：`fde2e-browser`，后续名称迁移为 `jixo-browser`
- 首个验收平台：官方 CEF、Intel macOS x64
- OpenSpec：`openspec/changes/propose-database-managed-app-storage`

## 摘要

上游 issue 230 提议将 dweb app 从文件系统管理迁移到数据库管理。当前 Rust
实现已经把已安装应用的 metadata 和 ZIP 放进 `local-apps.sqlite3`，并使用事务
完成安装和更新。它仍然依赖选择 `metadata.json` 和相邻 ZIP，预览应用仍绑定文件，
运行时会把整个 ZIP 展开到内存，数据库也没有完整的修订、备份、恢复、迁移和远程
仓库边界。

本 RFC 提议把 SQLite 作为本地权威存储，使用不可变应用修订、内容寻址分块、活动
修订指针和可恢复安装事务。现有 PLAOC ZIP 作为导入格式保留。PostgreSQL 只作为
未来远程仓库的服务端实现，浏览器不直接连接 PostgreSQL，也不把 SQL 或数据库凭据
暴露给应用页面。

## 目标

- 安装、更新、卸载、回滚和崩溃恢复具有明确的原子性。
- 失败更新不会破坏当前可运行的活动修订。
- 应用元数据可以查询，资产可以按路径和 Range 增量读取。
- 相同内容在多个版本之间可以去重，同时保留独立版本身份。
- 现有 `metadata.json` 加 ZIP 包无需修改即可导入。
- 支持数据库备份、可移植导出、恢复和旧 schema 迁移。
- CEF、WKWebView、WebView2 和 Android WebView 共用 Rust 存储接口。
- 为未来远程分发提供签名 manifest、可恢复分块和撤销边界。

## 非目标

- 不把 PostgreSQL 作为桌面端运行依赖。
- 不让 Renderer 直接访问 SQLite、PostgreSQL、对象存储或宿主机路径。
- 不在本 change 中修改 PLAOC 页面 JavaScript API。
- 不在未完成导入、回滚和兼容验收前移除 ZIP 包格式。
- 不仅凭数据库宣称已经完成分布式一致性或 JavaScript 严格零拷贝。

## 当前实现和迁移边界

当前 `src/apps.rs` 已完成以下行为：

```text
metadata.json + 相邻 ZIP
        │ Manifest 校验、ZIP 校验、SHA-256
        ▼
local-apps.sqlite3
        │ metadata BLOB + archive BLOB
        ▼
CEF scheme handler
        │ 读取 ZIP，展开 usr/www 到内存
        ▼
https://www.<app-id>.dweb
```

迁移必须能够直接读取现有 `applications(id, revision, metadata, archive)`
表，不要求旧的 metadata 或 ZIP 文件仍然存在。无效记录进入 quarantine 报告，
有效应用继续可用。迁移完成前保留备份和迁移 receipt，避免一次升级失败导致应用
全部消失。

## 推荐架构

```text
PLAOC manager / installer
          │ AppStore API
          ▼
Rust AppStore
 ├── SQLite metadata, revisions, active pointers and transactions
 ├── content-addressed chunks and file index
 ├── signature, quota, retention and garbage collection
 └── optional repository adapter
          │ verified AssetReader
          ▼
CEF / WKWebView / WebView2 / Android WebView scheme handler
```

应用表保存活动修订指针，修订表保存 canonical manifest、版本、包摘要、签名和
状态，文件表保存逻辑路径、MIME、大小和 chunk digest，chunk 表保存不可变内容。
安装下载、解压和哈希计算在 staging 阶段进行。只有全部校验成功后，短事务才会
更新活动指针。旧修订在保留期内继续可读，打开的页面关闭后才允许回收内容。

初始 chunk 大小建议为 1 MiB。小设备可以使用 256 KiB，大媒体应用可以使用
4 MiB。具体数值以 Intel macOS x64 的 CPU、RSS、首字节时间、Range 吞吐和磁盘
写入测量决定。

## 数据库选型

| 方案 | 优点 | 主要问题 | 结论 |
| --- | --- | --- | --- |
| SQLite 加单个 archive BLOB | 依赖少，事务和备份简单 | 大包复制、全量解压、峰值内存高 | 兼容迁移格式，不作为最终资产布局 |
| SQLite 加不可变 chunk | 离线可用，原子指针，内容去重，Range 读取 | 需要 schema、GC 和迁移 | 本地默认方案 |
| 桌面端 PostgreSQL | 查询和并发能力强 | 需要服务进程、升级、认证和恢复 | 不作为桌面端默认 |
| 数据库元数据加文件对象 | 流式读取简单 | 数据库和文件存在两个一致性域 | 作为可选 blob backend，不作为默认 |
| 直接连接远程数据库 | 复用数据库查询 | 暴露凭据，耦合 schema，离线失败 | 拒绝，使用仓库协议 |

SQLite WAL 只适用于同一台机器上的进程。备份必须使用 SQLite backup API 或
`VACUUM INTO`，不能只复制启用 WAL 时的主数据库文件。远程仓库可以使用
PostgreSQL 保存元数据，使用对象存储保存 chunk，并通过 HTTPS 返回签名 manifest
和 Range 数据。

## 安全边界

- 导入时继续校验应用 ID、版本、manifest、SHA-256、签名、ZIP 路径、符号链接、
  解压大小和文件数量。
- chunk 以 digest 寻址且不可变，活动指针使用应用 ID 加修订的复合外键。
- 失败事务标记为 aborted，异常记录进入 quarantine，不自动从未知文件路径回退。
- scheme handler 只能读取当前 origin 的已验证路径，不得读取 `usr/server`、
  数据库路径、staging 路径或其他应用内容。
- 所有查询设置 BLOB、SQL、页数、单应用和全局配额，写入使用单 writer 和
  busy timeout。
- 远程 manifest 必须验证签名和撤销状态。哈希只能证明内容完整，不能证明发布者。

## 分阶段实施

### 阶段一：存储接口和迁移

- 冻结 `AppStore`、`AssetReader`、错误码、schema 版本和策略默认值。
- 实现旧 `applications` 表迁移、receipt、quarantine 和崩溃恢复。
- 保持现有 manager、profile 和 CEF 行为不变。

### 阶段二：不可变修订和增量资源

- 实现 revision、active pointer、chunk、file index 和 install transaction。
- 将 CEF scheme handler 改为单资产和 Range 读取。
- 添加回滚、保留期、GC、备份、导出和导入。

### 阶段三：远程仓库

- 定义签名 manifest、分块 Range、断点续传、撤销和冲突策略。
- 用 mock HTTPS 服务完成本地验证，不要求客户端安装 PostgreSQL。
- 之后再评估服务器端 PostgreSQL 和对象存储部署。

## 验收指标

- 100 个应用和 1,000 个修订的冷启动、列表查询和 RSS。
- 1 KiB、64 KiB、1 MiB、16 MiB、256 MiB 资产的首字节、吞吐、CPU、分配次数、
  峰值 RSS 和磁盘写入。
- 旧 archive BLOB 方案与 chunk 方案的对照。
- 安装、更新、回滚、卸载、迁移、备份、恢复和每个故障注入点。
- 并发读写、Range、重复 chunk 去重、超额拒绝和 GC。
- 普通网页、私有 Profile、错误 origin 和路径穿越都不能读取应用资产。
- 通过官方 CEF 的 Intel macOS x64 完整验收后，才归档该 OpenSpec change。

## 参考

- [上游 issue 230](https://github.com/BioforestChain/dweb_browser/issues/230)
- [SQLite WAL](https://www.sqlite.org/wal.html)
- [SQLite limits](https://www.sqlite.org/limits.html)
- [SQLite backup API](https://www.sqlite.org/backup.html)
- [SQLite internal versus external BLOBs](https://www.sqlite.org/intern-v-extern-blob.html)
- [PostgreSQL logical replication restrictions](https://www.postgresql.org/docs/current/logical-replication-restrictions.html)
