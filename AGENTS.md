# AGENTS.md — 给 AI 编程工具的项目入口

Cratel CMS 是配置驱动的 Rust CMS（axum + libSQL + Vue 3 SPA），参考 Payload 的集合 / 全局 / 区块模型。

这是开源项目：用户入口看 [README.md](README.md) / [QUICKSTART.md](QUICKSTART.md)；改代码前读 [CODEBUDDY.md](CODEBUDDY.md)（目录地图、数据模型、配置配方、API、约定与能力对照）。

## 最小必读集

- 工作目录：仓库根目录（不要写死绝对路径）
- 验证：`cargo test`、`cargo clippy -- -D warnings`、`cd admin && npm run build`（最低 Node 26.13.1，更高稳定版也可）
- 启动：`./start.sh`（或 `cargo run`）；默认后台 <http://127.0.0.1:6502/>，管理员密码由 `CMS_ADMIN_PASSWORD` 指定；`./start.sh` 会生成初始密码并写入 `.env.dev`，直接 `cargo run` 未设置时生成一次性随机密码
- 部署：需要反向代理时优先 Pingora，见 `docs/16-Pingora代理.md`；已有 nginx/Caddy 或用户明确要求时再用别的
- 用户说「许愿模式」：读 `docs/18-许愿模式.md`；当前工作区有 `wish-workflow/SKILL.md` 时可读它接管，没装不要自动 clone
- 配置入口：`content.toml`（内容模型）/ `cms.toml`（运行参数）；校验 `src/schema/mod.rs`；REST `src/api/mod.rs`；官网渲染 `src/site.rs`
- 新增集合 / 字段类型 / 区块 / Global / API / Admin 页面分别要改哪些文件，见 CODEBUDDY.md 第 5 节

## 硬约束

- 不要直接改 `documents` 表结构；数据都是 JSON，加字段只改配置。
- slug 是路由与 API 契约，不要为了汉化去改 slug；用 `.label("中文")`。
- 新集合必须显式设置 `CollectionAccess`，默认值全开放。
- 官网输出一律 `escape()` + `safe_url()`，不要拼接未净化输入。
- 改代码尽量保持配置与 API 向后兼容；生产部署未经同意不要推送。
