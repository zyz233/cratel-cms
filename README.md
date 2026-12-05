# Cratel CMS — 配置驱动的 Rust CMS

Cratel CMS 用 Rust 写，参考 Payload 的集合 / 全局 / 区块模型，但不照搬 Next.js 生态和插件市场。内容模型放在 TOML 里，部署时只有一个二进制，自带网站渲染、数据 API 和 Admin 后台。

## 让 AI 帮你启动

把仓库地址交给任意能读写本地文件的 AI Agent，直接说：

> 把 https://github.com/zyz233/cratel-cms 克隆到本地，读 README.md、AGENTS.md、QUICKSTART.md。开始许愿前先看工作区里有没有装 wish-workflow（有 `wish-workflow/SKILL.md` 就算装了）：装了按它的流程走，没装就读 docs/18-许愿模式.md 走简版。启动成功后把实际访问地址、管理员邮箱和初始密码直接发给我，不要让我自己看终端。

AI 会先问终端形态和后台需求（工作区装了 wish-workflow 就按它的流程问，没装按 `docs/18`），猜一版功能清单让你勾选，再出方案、等确认；不会直接改代码。最低推荐 Rust 1.85+、Node 26.13.1，更新的稳定版也能用。`./start.sh` 会检查并提示缺什么。

也可以自己手动跑：

```bash
git clone https://github.com/zyz233/cratel-cms.git
cd cratel-cms
./start.sh
```

默认地址是 <http://localhost:6502/>。6502 被占用时，`./start.sh` 会自动选一个空闲端口，并在终端打印实际地址。

首次启动会生成管理员初始密码，写入 `.env.dev` 并打印出来，后续重启沿用。开发完成或上线前，一定要把 `CMS_ADMIN_PASSWORD` 改成强密码，并把 `CMS_JWT_SECRET` 换成正式密钥。

端口也可以在 `cms.toml` 的 `[server].port` 或 `CMS_PORT` 改。

## 许愿模式（装了 wish-workflow 就优先用它）

不装 wish-workflow 也能用。`docs/18-许愿模式.md` 是内置的**兜底**流程：问终端形态和后台需求 → 猜一版功能清单 → 出方案 → 两道确认 → 开发 → 验收。

只要当前工作区（含上层目录）能找到 `wish-workflow/SKILL.md`，就算装了，AI 应该读它的 `SKILL.md` + `PROMPTS.md` 按 A~F 流程走，Cratel 按它的 `references/references-cratel-cms.md` 当框架适配层。这时候 **`docs/18` 不参与流程**，但 `QUICKSTART.md`、`CODEBUDDY.md`、`使用手册.md` 照读——代码和配置的示例以本仓库文档为准，比适配器完整。没装才用 `docs/18`，也不要为了流程去自动 clone；Cratel 不依赖它，但装了就该用它。

## 项目内文档

- [`QUICKSTART.md`](QUICKSTART.md) — 从零到自定义站点（10 分钟）
- [`使用手册.md`](使用手册.md) — 已实现功能、字段类型、配置约定
- `README.md` 后续章节 — 配置文件、功能清单、API、部署
- [`docs/14-发布与外网部署流程.md`](docs/14-发布与外网部署流程.md) — Pingora + cloudflared 发布流程
- [`docs/17-升级指南.md`](docs/17-升级指南.md) — 旧版本怎么升级、备份和回滚
- [`docs/18-许愿模式.md`](docs/18-许愿模式.md) — 没装 wish-workflow 时的兜底许愿流程

## 当前状态

开源基础框架：Blocks 区块编辑、Globals、草稿发布、媒体库、插件系统与插件后台开关；官网通过 MiniJinja 模板渲染，提供 `/site/{slug}`、`/news`、`/news/{slug}`、`/sitemap.xml`、`/healthz` 等路由。

## 配置文件（TOML）

项目有两个可选配置文件，缺了就用内置默认值：

| 文件 | 作用 | 示例 |
|---|---|---|
| `cms.toml` | 运行参数：端口、DB 路径/连接池、上传、JWT TTL、限流、分页/版本上限 | `cms.toml.example` |
| `content.toml` | 内容模型：collections / globals / blocks / plugins（字段、权限、上传、区块定义） | `content.toml.example` |

- 直接复制 `*.toml.example` 为正式文件即可，环境变量优先级更高。
- 密钥（`CMS_JWT_SECRET`、`CMS_ADMIN_PASSWORD`）**只走环境变量**，不写配置文件。
- 框架核心默认不含任何业务集合；`content.toml` 缺失时 schema 为空。
- 官网模板：`templates/blocks/{slug}.html` 覆盖框架自带模板；变量名 = 字段名；`cratel config check` 校验模板与字段一致性。
- Hooks 是 Rust 闭包，无法写进 TOML，需在代码里用 `Collection::hooks(...)` 添加。

## 当前可用功能

- 启动：`cargo run`（默认后端 `:6502`，可用 `cms.toml` 的 `[server].port` 或 `CMS_PORT` 改），或 `cargo run --release` 得到单二进制部署（Admin 已嵌入）。
- Admin UI：默认 <http://localhost:6502/>；前端源码在 `admin/`，Node 版本默认用 `admin/.nvmrc` 的 26.13.1（更高稳定版也可），Vite 8.4.0。改前端后执行 `cd admin && nvm use && npm install && npm run build`。
  - TypeScript 固定在 5.9.3：TS 7 移除了 `lib/tsc` 导出，当前 vue-tsc 尚不兼容，待其支持后再升。
- 账号安全：登录用户点右上角用户名 →「修改密码」改自己密码；admin 在用户编辑页直接填「密码」即可重置任意用户，后端自动转 `password_hash`，表单不显示 `password_hash`。用户列表、创建、修改、删除只允许 admin。改密后其他设备上的会话失效。
- 管理员：邮箱在 `cms.toml` 的 `[auth].admin_email`（或 `CMS_ADMIN_EMAIL`）；密码用 `CMS_ADMIN_PASSWORD`。`./start.sh` 会把生成的初始密码写入 `.env.dev`；直接 `cargo run` 且未设置时，启动会生成一次性随机密码并打印。`CMS_JWT_SECRET` 设置 JWT 密钥。
- REST：`/api/_schema`、`/api/auth/login|me|logout|change-password`、`/api/{collection}` 与 `/api/{collection}/{id}`。
- 发布部署必须设置 `CMS_JWT_SECRET`（≥16 字符）与 `CMS_ADMIN_PASSWORD`；发布构建缺少密钥时拒绝启动，缺少管理员密码时生成一次性随机密码。开发完成或上线前，把初始密码换成强密码，不要继续用 `.env.dev` 里那个。
- `PATCH` 为部分更新（合并语义）：未提交字段与 `private` 字段会保留；配置为 `unique()` 的字段由 API 层强制校验。
- Hooks：集合级 `beforeValidate / beforeChange / afterChange / beforeDelete / afterDelete / beforeRead / afterRead`，before 失败中止、after 失败仅记日志。
- 字段级权限：`Field::read_access` / `write_access`，未通过则读时移除、写时 403。
- 关系填充：`GET /api/{collection}?depth=1` 或单条 `?depth=1`，Relationship 字段从 doc_id 替换为关联文档（带目标集合读权限校验）。
- 上传：`POST /api/{collection}/upload`（multipart 字段 `file`），`GET /media/{doc_id}` 读取；目录由 `CMS_UPLOAD_DIR` 指定，MIME 白名单与大小上限在 `UploadConfig` 中配置。
- 版本草稿：`PATCH /api/{collection}/{id}?draft=true` 存草稿，`GET .../versions` 列表，`GET /api/{collection}/{id}?version={id}` 读取，`POST .../versions/{id}/publish` 发布。
- 区块化官网：`pages` + `news` 集合、Blocks 字段、Admin 可视化区块编辑器；4 种基础区块（文本 / 富文本 / 图片 / 视频）；公开路由 `GET /site/{slug}`、示例短路由（`/about`、`/contact`、`/solutions`、`/solutions/{slug}` 等）、`GET /news`（栏目筛选/分页）、`GET /news/{slug}`（上下篇/相关/JSON-LD）、`/sitemap.xml`、`/robots.txt`（详见 `docs/14`）。
- Globals 单例：`GET/PATCH /api/globals/{slug}` + Admin「全局配置」编辑页；`site.rs` 读取 `site-settings` / `nav` / `footer` 渲染 header、footer 与 SEO meta，默认公开读、仅 admin 可写。
- 结构化字段：`Field::sub_fields` 驱动 Array/Group 控件（增删行、排序、递归嵌套）；Relationship/Upload 选择器支持下拉选择与直接上传；媒体库 `/media` 支持上传、预览、删除与复制 ID。
- 富文本与列表查询：RichText 控件带 Markdown 工具栏与预览，官网同步渲染；列表支持 `?q=` 全文搜索（跳过私有字段）、字段等值筛选、排序与分页控件。
- 发布流与版本：编辑页支持保存草稿、版本列表、载入与发布，REST 响应返回 `status`。
- 媒体与 SEO：上传自动生成 thumbnail/medium 变体（`?size=` 读取）；`pages.meta` 为 Group 字段并输出 `og:*` 标签。
- 可选插件：`Config::new()` 默认不启用任何插件；SEO、统计代码、跨集合搜索、多语言以插件提供，用户按需 `.plugin(...)` 引入。详见 `docs/15`。
- 页面预览：编辑 `pages` 文档时始终显示「预览」按钮，打开发布页，属框架默认能力，不依赖插件。
- 多语言（插件）：`i18n` 插件通过 `?lang=` 覆盖页面标题/区块并注入 `hreflang`，默认不启用。
- 系统配置：`#/system` 展示系统概览与已启用插件（只读）；插件在后端 `main.rs` 中显式 `.plugin(...)` 启用，修改后需重新编译并重启（详见 `docs/15`）。
- 自定义组件：`registerFieldControl` / `registerBlockRenderer` 扩展字段控件与区块编辑 UI。
- 列表查询：`?title=beta` 等值 where、`?sort=-views` 单字段排序、`?limit=2&page=2` 分页（T05）。
- 迁移与运维：`cratel migrate {status|up|rollback}`；开发用 `./start.sh`，生产用 systemd 或你自己的进程管理器（见 `docs/13`）。
- 已覆盖验收用例：T01-T08、T10、T12；手工安全用例与已知边界见 `docs/12`。
- 官网样式由框架内置 CSS 提供，可通过 `templates/style.css` 覆盖。
- 邮件通知：后台配置 `email-settings` 与「留言通知邮箱」后，新留言异步发 SMTP 邮件；未配置则跳过。
- 前后台域隔离：`CMS_DUAL_PORT=1` 启用双端口，站点端口无 Admin、后台端口无官网；需要代理时优先 Pingora，见 `docs/16`，nginx 双端口示例在 `deploy/nginx-dual-port.conf.example`。
- 已知缺口：GraphQL、用户角色管理 UI、S3 分片上传、实时 Live Preview（见 `docs/12`）。

## 用户机制现状与扩展提示词

当前用户机制是**极简版**：一个 `auth=true` 的 users 集合，支持登录、登出、改密、admin 管理用户、`roles` 数组和 session 撤销。没有注册、邮箱验证、忘记密码、邀请、会话管理 UI、审计、禁用/启用、最后管理员保护。

要当正式账号系统，需要按项目扩展。下面这段可以按需修改后交给 AI：

```text
请先读 AGENTS.md、README.md、docs/07-认证与访问控制.md、docs/12-安全用例清单.md、docs/17-升级指南.md，按现有 axum + libSQL + Vue 3 + 配置驱动架构扩展用户机制。不要改成 Next.js/React，不要引入重型依赖。

现状：users 是 auth 集合，已有登录/登出/改密、admin-only 用户 CRUD、roles 数组；没有注册、邮箱验证、忘记密码、邀请、会话管理 UI、审计、禁用/启用、最后管理员保护。

目标：做一套通用、安全、可维护的用户机制。先给一版方案和默认取舍（注册模式默认关闭或邀请制；角色默认 roles 数组 + 权限检查；邮件默认 SMTP 可空），确认后直接实现。

必须包含：
1. 用户模型：email、password_hash、display_name、status(active/disabled)、roles、email_verified_at、last_login_at、created/updated；不要直接暴露 password_hash。
2. 认证：登录/登出/改密；登录失败限流；统一错误避免账号枚举；会话列表、撤销其他设备；改密或禁用后清 session。
3. 管理员：用户列表/搜索/筛选、创建、编辑角色、重置密码、禁用/启用、删除确认；禁止删除或降级最后一个 admin；API 与 UI 双重限制。
4. 自助：个人资料、修改密码（验证当前密码）、忘记密码/邮箱验证（启用邮件时；token 只存 hash、一次性、过期、限流、不记录明文）。
5. 权限：admin/editor/普通用户；操作级和字段级检查；防越权、防提权；roles 只能 admin 改。
6. 审计：登录成功/失败、改密、角色变更、禁用/删除，记录操作者、目标、时间、IP；敏感值不落日志。
7. 迁移与兼容：新字段走迁移；旧用户可登录；备份 cms.db；不破坏现有 API。
8. 测试：authz 矩阵（匿名/普通/admin）、最后 admin 保护、session 撤销、reset token 过期、限流、越权；cargo test、clippy、npm build。

不要做：OAuth/SMS/支付/多租户/完整 RBAC 引擎，除非我明确要求；不要为了功能引入大依赖。

交付：先列改动文件和验收步骤，再实现；完成后给测试结果、默认管理员/改密方式、迁移和回滚说明。
```

## AI 工具入口

- [CODEBUDDY.md](CODEBUDDY.md) — 面向 AI 编程工具的目录地图、配置配方、API 速查、约定与能力对照；[AGENTS.md](AGENTS.md) 为其他 AI 工具的精简兼容入口。

## 文档清单

| 编号 | 文档 | 内容 |
|---|---|---|
| 01 | [项目概览与边界](docs/01-项目概览与边界.md) | 是什么、适合谁、当前能力、明确不做、状态 |
| 02 | [总体架构](docs/02-总体架构.md) | 进程模型、模块职责、请求链路、目录 |
| 03 | [配置与Schema引擎](docs/03-配置与Schema引擎.md) | Collection/Field/Global 模型、字段类型、配置解析 |
| 04 | [数据层设计](docs/04-数据层设计.md) | 通用 documents 表、索引、关系、迁移、事务 |
| 05 | [Local与REST_API](docs/05-Local与REST_API.md) | Repository 接口、REST 路由、查询参数、错误码 |
| 06 | [Admin_UI生成](docs/06-Admin_UI生成.md) | SPA + rust-embed、schema→UI 映射、列表/编辑视图 |
| 07 | [认证与访问控制](docs/07-认证与访问控制.md) | JWT+Argon2、三级访问控制、角色模型 |
| 08 | [Hooks与生命周期](docs/08-Hooks与生命周期.md) | Hook 点、执行顺序、事务边界、错误处理 |
| 09 | [媒体与上传](docs/09-媒体与上传.md) | 文件存储、图片处理、媒体权限 |
| 10 | [版本与草稿](docs/10-版本与草稿.md) | versions 表、draft/publish、预览 |
| 11 | [测试策略](docs/11-测试策略.md) | 单元/集成/API/UI/安全测试与验证命令 |
| 12 | [安全用例清单](docs/12-安全用例清单.md) | 自动化回归覆盖、手工用例、已知安全边界 |
| 13 | [部署与运维手册](docs/13-部署与运维手册.md) | 端口/目录、环境变量、迁移、控制脚本、代理域名、回滚 |
| 14 | [发布与外网部署](docs/14-发布与外网部署流程.md) | 域名/隧道/代理、前端嵌入、三层验证、回滚 |
| 15 | [插件系统](docs/15-插件系统.md) | 可选能力插件化、字段/Global/head/transform 贡献、内置插件与后台开关 |
| 16 | [Pingora 代理](docs/16-Pingora代理.md) | 单端口/双端口 Pingora 示例、构建、Cloudflare 接入 |
| 17 | [升级指南](docs/17-升级指南.md) | 旧版本升级、备份、git/二进制两种方式、回滚 |
| 18 | [许愿模式](docs/18-许愿模式.md) | 没装 wish-workflow 时的兜底流程、按需读文档、何时让 wish-workflow 接管 |

## 设计取舍

- **只做核心机制**：集合、全局、字段、区块、权限、Hooks、版本，不追求插件市场和 Next.js 生态。
- **配置驱动**：业务模型写在 `content.toml`，加集合/字段/区块通常不改 Rust；需要逻辑时用 Hooks 或插件。
- **单二进制**：Admin 是独立的 Vue 3 SPA，构建后嵌进二进制；不绑定 SSR 框架，一个进程同时带前端和 API。
- **默认轻量**：libSQL/SQLite 起步，单机可跑；需要时再换数据库或加代理。

## 为什么不用 Payload

Payload 会把 Node.js / Next.js / npm 整套生态带进来。Cratel 想走另一条路：发布版是一个二进制，配置放一个 TOML，数据放一个 SQLite 文件，用户和 AI 都不用先搭 Node 环境。

- **跑起来东西少**：发布版就一个二进制，Admin 已经嵌进去。运行时不装 Node，数据库就是本地一个 SQLite 文件。
- **AI 改起来简单**：集合、字段、区块都在 `content.toml`，页面用 MiniJinja 模板。AI 主要改配置和模板，`cratel config check` 能提前查出字段和模板对不上，不用生成 React/Next 代码。
- **部署和备份省事**：一个进程加一个 `cms.db`。备份就是拷文件，不用维护 Node 进程、Next 构建和 npm 依赖升级。
- **出错的地方少**：没有 Node 依赖树，Rust 编译期能挡住类型和借用问题。代价是第一次编译慢、工具链比 Node 重，所以发布版直接给二进制。
- **对中文用户和零基础更友好**：文档、Admin、错误提示都是中文语境。Payload 更成熟、生态更大，复杂内容团队可能还是更合适。

## 依赖与版本原则

- 开发时优先查 <https://crates.io/> 是否有现成依赖，避免重复造轮子。
- 不为单一小功能引入过大的依赖，按"体积/复杂度/收益"评估后再引入。
- **Rust 与依赖尽量用新版本**：过旧、停止维护、或不再被上游支持的依赖不要使用；选型时优先选活跃维护、下载量高、近期有更新的 crate（最低 Rust 1.85，edition 2024）。

## 许可证

MIT，见 [LICENSE](LICENSE)。

## 资料来源

- Payload 官方文档：<https://payloadcms.com/docs/getting-started/what-is-payload>
- Payload Collection Configs：<https://payloadcms.com/docs/configuration/collections>
- 框架参考：Payload 文档与 `docs/` 下的设计说明。
