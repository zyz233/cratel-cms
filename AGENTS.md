# AGENTS.md — 通用 AI 工具入口

本项目是配置驱动的 Cratel CMS（axum + libsql + Vue 3 SPA），对标 Payload CMS 核心机制。

修改前请先读 [CODEBUDDY.md](CODEBUDDY.md)：里面有目录地图、数据模型、6 种常见配置配方、API 速查、约定禁忌和与 Payload 的差距分析。

## 最小必读集

- 工作目录：`/path/to/cratel`
- 验证：`cargo test`、`cargo clippy -- -D warnings`、`cd admin && npm run build`（必须 Node 26.13.1）
- 启动：`./start.sh`（或 `cargo run`）；本地后台 <http://127.0.0.1:6502/>，管理员密码由 `CMS_ADMIN_PASSWORD` 指定，未设置时启动会生成随机密码并打印一次
- 配置入口：`content.toml`（内容模型）/ `cms.toml`（运行参数）；校验 `src/schema/mod.rs`；REST `src/api/mod.rs`；官网渲染 `src/site.rs`
- 新增集合 / 字段类型 / 区块 / Global / API / Admin 页面分别要改哪些文件，见 CODEBUDDY.md 第 5 节

## 硬约束

- 不要直接改 `documents` 表结构；数据都是 JSON，加字段只改配置。
- slug 是路由与 API 契约，不要为了汉化去改 slug；用 `.label("中文")`。
- 新集合必须显式设置 `CollectionAccess`，默认值全开放。
- 官网输出一律 `escape()` + `safe_url()`，不要拼接未净化输入。
- 生产部署：未经用户明确同意，不要推送到生产服务器。
