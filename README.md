# 伏线 · Inkthread

一套可自托管的卡片盒笔记工具。用浏览器写卡、翻阅、建立双向引用，或通过 MCP 让 Agent 共同维护同一个空间。

已实现卡片容量计量和续卡规划。运行 `cargo test --locked -p inkthread-core` 验证领域规则。

应用采用全栈 Rust，Web 端使用 NSH，服务端使用 Axum、rmcp 和 SQLite，目标是单二进制部署。

- [产品需求与验收](docs/requirements.md)
- [技术选型与工程设计](docs/engineering.md)
- [开发、验证与发布](docs/development.md)
- [协作规约](AGENTS.md)
