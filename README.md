# 伏线 · Inkthread

自托管的卡片盒。打开桌面直接书写，沿引用翻阅，或让 Agent 通过 MCP 读写同一份卡片。

## 本机运行

在空目录中执行 `./inkthread`，打开 <http://127.0.0.1:8765>。首次使用时展开「新建或恢复空间」，填写新空间名称、至少 10 位的口令及服务器生成的 `data/setup.key`。已有空间只需名称和口令。

加密空间重启后由 Web 登录解锁。设置中可签发单空间令牌，供支持 Streamable HTTP 的 MCP 客户端连接 `/mcp`。令牌拥有整个空间的读写权限。

## 从源码构建

使用 Rust stable、C 编译工具链、Perl、Make 和 bash。Linux x86-64 是当前验证平台。

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.114 --locked
bash ci/build-web.sh release
cargo build --locked --release -p inkthread-server
cp target/release/inkthread-server inkthread
./inkthread
```

日常开发用 `bash ci/build-web.sh` 构建调试版网页，然后执行 `cargo run --locked -p inkthread-server`。只改规则时可直接运行 `cargo test -p inkthread-core`。

- [部署与恢复](docs/operations.md)
- [平台适配与接口](docs/ports.md)
- [产品需求与验收](docs/requirements.md)
- [技术选型与工程设计](docs/engineering.md)
- [开发、验证与发布](docs/development.md)
- [协作规约](AGENTS.md)
