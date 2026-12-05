# AGENTS.md — 给 AI 编程工具的项目入口

Cratel CMS 是配置驱动的 Rust CMS（axum + libSQL + Vue 3 SPA），参考 Payload 的集合 / 全局 / 区块模型。发布版是一个二进制、一份 TOML 配置、一个 SQLite 文件。

**这是开源项目**（`github.com/zyz233/cratel-cms`）。用户入口看 [README.md](README.md) / [QUICKSTART.md](QUICKSTART.md)；**改代码前必读 [CODEBUDDY.md](CODEBUDDY.md)**（目录地图、数据模型、配置配方、API 速查、约定与踩坑记录）。本文件只做入口导航，不重复细节。

## 必读顺序（别一次全读）

1. [README.md](README.md) — 用户视角：能做什么、怎么起、配置在哪。
2. [QUICKSTART.md](QUICKSTART.md) — 10 分钟从零到自定义站点，含配置校验闭环。
3. [CODEBUDDY.md](CODEBUDDY.md) — AI 契约：改集合/字段/区块/API/Admin 分别动哪些文件。
4. 许愿入口：用户说「我想做个 XX」时，先看装没装 wish-workflow（当前工作区或上层有 `wish-workflow/SKILL.md`）。装了按它的流程走，没装才读 `docs/18-许愿模式.md`。

其余 `docs/01~17` 按任务查，不要全量加载：配置看 03/04/05，Admin 看 06，认证看 07/12，部署看 13/14/16/17，插件看 15。

## 最小命令集

工作目录：**仓库根目录**。不要写死本机绝对路径，这个仓库会被 clone 到任何地方。

```bash
./start.sh                     # 推荐：查 Node/cargo → 生成配置 → npm build → cargo build → config check → 起服务并打印地址
cargo test                     # 全量单测，交付前必须全绿
cargo clippy -- -D warnings    # 严格 lint
cargo build                    # 开发二进制 target/debug/cratel
cargo build --release          # 发布二进制（Admin 已嵌入）
cd admin && npm run build      # 前端改动后必须重建，否则 Admin 用的是旧 dist
```

- **二进制名是 `cratel`**，不是 rust_cms、不是 cms。CLI：`cratel serve`、`cratel config check`、`cratel migrate {status|up|rollback}`。
- 在本机工作区里 `target/` 是共享的（`www_temp/target`），二进制在 `../target/debug/cratel`；普通 clone 则是 `./target/debug/cratel`。
- Node 最低 **26.13.1**（`admin/.nvmrc`，更高稳定版也可）；TypeScript 固定 **5.9.3**，不要升 7（vue-tsc 不兼容）。

## 启动与访问

- 默认后台 <http://127.0.0.1:6502/>，官网示例 `/site/{slug}`。端口改用 `cms.toml` 的 `[server].port` 或 `CMS_PORT`。
- 管理员邮箱 = `cms.toml` 的 `[auth].admin_email`（或 `CMS_ADMIN_EMAIL`，默认 `admin`）；密码 = `CMS_ADMIN_PASSWORD`。
- `./start.sh` 首次会生成随机 JWT 密钥和管理员初始密码写进 `.env.dev` 并打印；直接 `cargo run` 未设置时生成一次性随机密码。
- `CMS_JWT_SECRET`（≥16 字符）在 **release 构建** 里必填，缺失拒绝启动。密钥只走环境变量，不写任何配置文件。

## 目录地图（粗粒度，细节见 CODEBUDDY 第 3 节）

| 路径 | 职责 |
|---|---|
| `src/config/mod.rs` | Collection / Global / Field / BlockDefinition / Config builder（改配置模型看这里） |
| `src/schema/mod.rs` | 配置校验（slug、重复字段、relation、blocks 引用） |
| `src/repository/mod.rs` | documents / doc_fields / versions 表，CRUD 与列表查询 |
| `src/api/mod.rs` | REST handlers、权限、上传、版本、关系填充 |
| `src/render/` + `src/site.rs` | 官网渲染：MiniJinja 模板、`templates/blocks/{slug}.html`、`safe_url`/`json_parse` |
| `src/main.rs` | 配置加载、管理员种子、路由注册、`cratel` 子命令分发 |
| `admin/src/` | Vue 3 SPA（views / components / router / api client） |
| `templates/` `static/` | 站点模板（layout / style / blocks）与静态资源（`/assets/`） |
| `docs/` | 01~18 设计、安全、部署、插件、游戏无关 |

## 硬约束（会出数据事故，优先于任何"我觉得更好"）

1. **不要改 `documents` 表结构**：内容都是 JSON，加字段只改 `content.toml`；不要用裸 SQL 改数据（会让 `doc_fields` 索引和 JSON 不一致）。
2. **slug 是路由与 API 契约**，不要为了汉化去改 slug；显示名用 `.label("中文")`。collection/global slug 只能小写字母数字下划线连字符，block slug 允许驼峰。
3. **新集合必须显式写 `access`**：`CollectionAccess` 默认全 `Anyone`，漏配就是裸奔。auth/users 集合保持 admin-only。
4. **敏感字段必须 `.private()`**，否则会出现在 REST 响应里；密码只允许后端 hash 成 `password_hash`。
5. **官网输出一律 `escape()` + `safe_url()`**（只放行 `/`、`http://`、`https://`），不要拼未净化输入。
6. **新增组合区块只改配置和模板**：`content.toml` 加 `[[blocks]]` + 写 `templates/blocks/{slug}.html`；同时把 slug 加进 `pages.blocks` 字段的 `allowed_blocks`，否则后台选不到。用 `cratel config check` 验，不要凭感觉。
7. **`templates/style.css` 是整份替换内置 CSS**（不是追加）：要覆盖就整份写，并在 `layout.html` 放 `{{ style }}` 插槽，只写几行会让整站裸奔。
8. **不要用 `cmd &` 起服务**：会留下无 PID 文件的孤儿进程，旧进程还会占着 DB，登录报 readonly database。开发用 `./start.sh` 或 `cratel_ctl.sh`，生产用 systemd。
9. **`cargo test` 不更新 `target/debug/cratel`**：改完代码要验 HTTP 行为，先 `cargo build` 确认二进制时间戳变了，再彻底杀掉旧进程（旧进程会静默占住端口，新二进制起不来也不报错）。
10. **保持配置与 API 向后兼容**；生产部署未经用户明确同意不要推送、不要碰服务器。

## 本机工作区附加约定（仅限 `/Volumes/2T/deepseek_files/rust` 下这份副本）

- 目录名 = 仓库名：**`www_temp/cratel-cms`**（2026-12-05 从 rust_cms 改名，别再改回去）。
- **禁止在这里跑 `cargo clean`**：`target/` 是整个 `www_temp/` 共享的，清掉会让其他项目全部重编。
- 本地服务用 `/Volumes/2T/deepseek_files/rust/cratel_ctl.sh {start|stop|restart|status|migrate}`；旧的 `rust_cms_ctl.sh` 只是转发壳。
- 这里存有益海时期的 `cms.db` 旧数据：**不要删、不要覆盖、不要为了"干净"重建**。动库前连同 `-wal`/`-shm` 一起备份。
- 正式部署位 `www/cratel-cms` 尚未创建；上线流程见 `docs/14`，本工作区 SOP 见 `rust/www/发布流程.md`。

## 许愿模式与 wish-workflow 的关系

用户说「许愿模式 / 我想做个 XX / 帮我从零做」时，先分清装没装 wish-workflow：

1. **找**：当前工作区（含上层目录）有没有 `wish-workflow/SKILL.md`；用户说过装了但没找到，就问一句装在哪，别自己猜。
2. **装了** → **默认按 wish-workflow 的 A~F 流程走**（读它的 `SKILL.md` + `PROMPTS.md`），Cratel 按它的 `references/references-cratel-cms.md` 当框架适配层。**`docs/18` 这时一个字都不读**（不看它的访谈顺序，也不看它的确认步骤）；但 `QUICKSTART.md`、`CODEBUDDY.md`、`使用手册.md`、`docs/03~05` 照常读——那是代码和配置参考，示例比适配器全，以仓库文档为准。
3. **没装** → 走 `docs/18-许愿模式.md` 的简版流程（问终端形态和后台需求 → 猜功能清单 → 出方案 → 两道确认 → 开发 → 验收），**不要为了许愿自动 clone** wish-workflow；用户明确说要装，再装。

Cratel 不是 wish-workflow 的前置依赖，但装了就该让 wish-workflow 接管；改错别字、改个颜色、修一个明确的小 bug 不需要整套流程，直接做。

## 改完必须验证（缺一项不算完成）

```bash
cargo test && cargo clippy -- -D warnings && cd admin && npm run build && cd ..
../target/debug/cratel config check          # 普通 clone 用 ./target/debug/cratel
curl -s http://127.0.0.1:6502/healthz        # {"status":"ok"}
curl -s http://127.0.0.1:6502/api/_schema | head
```

涉及权限/输出时再加：未登录写操作 401、跨用户资源 403、`javascript:` URL 被过滤、`<script>` 被转义。前端有改动必须重新 `npm run build` 并确认 Admin 页面真的变了，不要只看 HTTP 200。
