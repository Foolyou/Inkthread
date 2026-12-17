# 平台适配与接口

## 新客户端的最小接入路径

先用 `inkthread-client` 创建独立 Client。每个窗口保留一份状态和一个随机会话标识。原生窗口可以直接调用 Rust API，通过 FFI 接入时可将 dispatch 的 JSON 入参与返回值映射到目标平台。Web 的 wasm_bindgen 入口在 crates/ui/src/lib.rs，浏览器网络适配在 crates/ui/web/transport.js。

| 责任 | 共享实现 | 宿主提供 |
| --- | --- | --- |
| 卡片 | core 的容量、编号比较、引用与源码范围 | 富文本与原始 Markdown 双向转换、选区和输入法 |
| 数据 | protocol 的 Card、View、Desk 和变更集 | HTTP、凭据保管、连接状态 |
| 会话 | client 的书签、翻阅栈、草稿、版本、重试与增量应用 | UUID、定时器、系统生命周期、视口与手势 |
| 服务 | application 的 Engine 和 Repository | server 解析身份与时间，storage-sqlite 实现事务 |
| 交付 | 同一套命令与版本协议 | 平台打包、系统目录权限和凭据存储 |

浏览器使用 NSH RichEditor 的 MarkdownFormat 和 starter schema 解析内容，Rust 生成阅读视图。浏览器适配层用 contenteditable 处理输入，用 DOM 事件管理浮动工具、文件、剪贴板和手势。NSH 的绘制运行时没有进入共享客户端。新宿主要实现自己的渲染和输入适配。

## 传输约定

1. POST /login，发送 workspace 与 password，保管 HttpOnly Cookie。浏览器使用服务配置的 Origin。每次 API 请求带独立的 X-Ink-Tab，收到 X-Ink-Session 后原样回传，防止其他窗口换空间后将写入发给错误的目标。
2. POST /api，JSON 的 type 指定命令，schema_version 默认 1。先发送 Client::pull(true)，以 Client::apply 应用快照。WebSocket /events 只发送序号。重连、切回前台或收到新序号时发送 pull(false)，遇到 RESYNC 重取快照。增量窗口为 100 次变更。
3. 编辑时先 begin，再发 lease_acquire，将回执交给 dispatch("lease", receipt)。每 15 秒续租一次。60 秒过期后旧租约失效。输入法提交后调用 edit，停笔约 700 毫秒或失焦时调用 save。只在收到持久化成功回执后 ack。网络错误保留 pending，重试发送原请求。冲突时保留草稿，对照或另存。结束后释放租约。
4. 除卡片草稿外的变更用 Client::request 构造，调用者提供唯一 operation_id。按错位风险使用整体或字段版本。MCP 的 card_append 和 card_patch 读取 fields[field]，缺失时取 0。preconditions 可列出来源卡片的 card_id 和 revision。
5. 在新客户端重复执行 crates/client 的原生会话样本，并以 tests/service.py 的两会话场景验证协议。客户端与核心无浏览器、网络库、NSH、SQLite 或 Tokio 依赖。CI 在 Cargo 元数据里检查依赖方向。

## 存储与后续演进

当前以每空间一个 SQLite 文件维护当前 View 和独立的历史、回执、变更、附件及操作记录表。每次事务比较旧序号，一次提交全部变化。该实现适合个人空间，写入时会序列化整个当前视图。进程内注册表串行处理请求。接入共享数据库前，应先按空间拆分执行器和事务，使用稳定 workspace ID 隔离每张表。

替换仓储需通过 Repository 的快照、回执、历史、增量和事务测试。OSS 可将附件改为不可变内容寻址对象，事务只提交引用。当前锁和历史均在服务端管理。引入协同合并时需新增文档操作版本、兼容读取、并发合并与快照迁移测试。
