# Cratel CMS — 配置驱动的 Rust CMS

Cratel CMS 是一个用 Rust 写的配置驱动 CMS：网站渲染、通用数据服务、Admin 后台，单二进制部署。

## 让 AI 帮你部署（不依赖 wish-workflow）

把仓库地址交给任意能读写本地文件的 AI Agent，直接说：

> 把 https://github.com/zyz233/cratel-cms 克隆到本地，读 README.md 和 QUICKSTART.md，用 ./start.sh 跑起来；它可能会自动选空闲端口，把它打印的访问地址和启动结果告诉我。

AI 会按仓库里的 README / QUICKSTART 完成：环境检查 → 生成配置 → 构建前端 → 编译 → 启动 → 健康检查。需要 Rust 1.85+ 和 Node 26.13.1，`./start.sh` 会检查并提示缺什么。

也可以自己手动跑：

```bash
git clone https://github.com/zyz233/cratel-cms.git
cd cratel-cms
./start.sh
```

默认地址是 <http://localhost:6502/>；如果 6502 被占用，`./start.sh` 会自动选一个空闲端口并在终端打印实际地址。首次启动会生成管理员密码并只打印一次；端口也可以在 `cms.toml` 的 `[server].port` 或 `CMS_PORT` 改。

## 推荐：配合 wish-workflow 体验更好（可选）

如果你想让 AI 从“我想做个 XX”开始，先规划、问细节、画骨架、再开发验收，推荐同时用 [wish-workflow](https://github.com/zyz233/wish-workflow)。Cratel CMS 是它的可选框架适配器，只在“网站渲染 / 带后台接口”的项目里按需导入。

- wish-workflow 负责：问终端形态和后台需求、出方案、两道确认、骨架图、验收与上线流程。
- Cratel CMS 负责：配置驱动的集合/全局/区块、REST API、Admin 后台、模板渲染。

**不用 wish-workflow 也完全可以**，按上面的 README / QUICKSTART 直接跑；框架本身不依赖它。

## 项目内文档

- [`QUICKSTART.md`](QUICKSTART.md) — 从零到自定义站点（10 分钟）
- [`使用手册.md`](使用手册.md) — 已实现功能、字段类型、配置约定
- `README.md` 后续章节 — 配置文件、功能清单、API、部署
- [`docs/19-发布与外网部署流程.md`](docs/19-发布与外网部署流程.md) — Pingora + cloudflared 发布流程
- [`docs/22-开源发布清单.md`](docs/22-开源发布清单.md) — 开源发布检查表

## 当前状态

开源基础框架：Blocks 区块编辑、Globals、草稿发布、媒体库、插件系统与插件后台开关；官网通过 MiniJinja 模板渲染，提供 `/site/{slug}`、`/news`、`/news/{slug}`、`/sitemap.xml`、`/healthz` 等路由。

## 配置文件（传统 TOML）

项目使用两个传统配置文件，均可选、缺失时用内置默认值：

| 文件 | 作用 | 示例 |
|---|---|---|
| `cms.toml` | 运行参数：端口、DB 路径/连接池、上传、JWT TTL、限流、分页/版本上限 | `cms.toml.example` |
| `content.toml` | 内容模型：collections / globals / blocks / plugins（字段、权限、上传、区块定义） | `content.toml.example` |

- 直接复制 `*.toml.example` 为正式文件即可；环境变量优先级高于配置文件。
- 密钥（`CMS_JWT_SECRET`、`CMS_ADMIN_PASSWORD`）**只走环境变量**，不写配置文件。
- 框架核心默认不含任何业务集合；`content.toml` 缺失时 schema 为空。
- 官网模板：`templates/blocks/{slug}.html` 覆盖框架自带模板；变量名 = 字段名；`cratel config check` 校验模板与字段一致性。
- Hooks 是 Rust 闭包，无法写进 TOML，需在代码里用 `Collection::hooks(...)` 添加。

## 当前可用功能

- 启动：`cargo run`（默认后端 `:6502`，可用 `cms.toml` 的 `[server].port` 或 `CMS_PORT` 改），或 `cargo run --release` 得到单二进制部署（Admin 已嵌入）。
- Admin UI：默认 <http://localhost:6502/>；前端源码在 `admin/`，Node 版本由 `admin/.nvmrc`（26.13.1）锁定，Vite 8.4.0。改前端后执行 `cd admin && nvm use && npm install && npm run build`。
  - TypeScript 固定在 5.9.3：TS 7 移除了 `lib/tsc` 导出，当前 vue-tsc 尚不兼容，待其支持后再升。
- 管理员：邮箱在 `cms.toml` 的 `[auth].admin_email`（或 `CMS_ADMIN_EMAIL`）；密码用 `CMS_ADMIN_PASSWORD`，未设置时首次启动生成随机密码并只打印一次；`CMS_JWT_SECRET` 设置 JWT 密钥。
- REST：`/api/_schema`、`/api/auth/login|me|logout`、`/api/{collection}` 与 `/api/{collection}/{id}`。
- 发布部署必须设置 `CMS_JWT_SECRET`（≥16 字符）与 `CMS_ADMIN_PASSWORD`；发布构建缺少密钥时拒绝启动，缺少管理员密码时生成一次性随机密码。
- `PATCH` 为部分更新（合并语义）：未提交字段与 `private` 字段会保留；配置为 `unique()` 的字段由 API 层强制校验。
- Hooks：集合级 `beforeValidate / beforeChange / afterChange / beforeDelete / afterDelete / beforeRead / afterRead`，before 失败中止、after 失败仅记日志。
- 字段级权限：`Field::read_access` / `write_access`，未通过则读时移除、写时 403。
- 关系填充：`GET /api/{collection}?depth=1` 或单条 `?depth=1`，Relationship 字段从 doc_id 替换为关联文档（带目标集合读权限校验）。
- 上传：`POST /api/{collection}/upload`（multipart 字段 `file`），`GET /media/{doc_id}` 读取；目录由 `CMS_UPLOAD_DIR` 指定，MIME 白名单与大小上限在 `UploadConfig` 中配置。
- 版本草稿：`PATCH /api/{collection}/{id}?draft=true` 存草稿，`GET .../versions` 列表，`GET /api/{collection}/{id}?version={id}` 读取，`POST .../versions/{id}/publish` 发布。
- 区块化官网：`pages` + `news` 集合、Blocks 字段、Admin 可视化区块编辑器；4 种基础区块（文本 / 富文本 / 图片 / 视频）；公开路由 `GET /site/{slug}`、示例短路由（`/about`、`/contact`、`/solutions`、`/solutions/{slug}` 等）、`GET /news`（栏目筛选/分页）、`GET /news/{slug}`（上下篇/相关/JSON-LD）、`/sitemap.xml`、`/robots.txt`（详见 `docs/19`）。
- Globals 单例：`GET/PATCH /api/globals/{slug}` + Admin「全局配置」编辑页；`site.rs` 读取 `site-settings` / `nav` / `footer` 渲染 header、footer 与 SEO meta，默认公开读、仅 admin 可写。
- 结构化字段：`Field::sub_fields` 驱动 Array/Group 控件（增删行、排序、递归嵌套）；Relationship/Upload 选择器支持下拉选择与直接上传；媒体库 `/media` 支持上传、预览、删除与复制 ID。
- 富文本与列表查询：RichText 控件带 Markdown 工具栏与预览，官网同步渲染；列表支持 `?q=` 全文搜索（跳过私有字段）、字段等值筛选、排序与分页控件。
- 发布流与版本：编辑页支持保存草稿、版本列表、载入与发布，REST 响应返回 `status`。
- 媒体与 SEO：上传自动生成 thumbnail/medium 变体（`?size=` 读取）；`pages.meta` 为 Group 字段并输出 `og:*` 标签。
- 可选插件：`Config::new()` 默认不启用任何插件；SEO、统计代码、跨集合搜索、多语言以插件提供，用户按需 `.plugin(...)` 引入。详见 `docs/21`。
- 页面预览：编辑 `pages` 文档时始终显示「预览」按钮，打开发布页，属框架默认能力，不依赖插件。
- 多语言（插件）：`i18n` 插件通过 `?lang=` 覆盖页面标题/区块并注入 `hreflang`，默认不启用。
- 系统配置：`#/system` 展示系统概览与已启用插件（只读）；插件在后端 `main.rs` 中显式 `.plugin(...)` 启用，修改后需重新编译并重启（详见 `docs/21`）。
- 自定义组件：`registerFieldControl` / `registerBlockRenderer` 扩展字段控件与区块编辑 UI。
- 列表查询：`?title=beta` 等值 where、`?sort=-views` 单字段排序、`?limit=2&page=2` 分页（T05）。
- 迁移与运维：`cratel migrate {status|up|rollback}`；开发用 `./start.sh`，生产用 systemd 或你自己的进程管理器（见 `docs/18`）。
- 已覆盖验收用例：T01-T08、T10、T12；手工安全用例与已知边界见 `docs/17`。
- 官网样式由框架内置 CSS 提供，可通过 `templates/style.css` 覆盖（规划中）。
- 邮件通知：后台配置 `email-settings` 与「留言通知邮箱」后，新留言异步发 SMTP 邮件；未配置则跳过。
- 前后台域隔离：`CMS_DUAL_PORT=1` 启用双端口，站点端口无 Admin、后台端口无官网；nginx 模板见 `deploy/nginx.conf.example`。
- 已知缺口：GraphQL、用户角色管理 UI、S3 分片上传、实时 Live Preview（见 `docs/17`）。

参考 Payload 的集合 / 全局 / 区块模型，用 Rust 实现一个配置驱动的无头 CMS。只做核心机制，不照搬 Next.js 生态和插件市场。

## AI 工具入口

- [CODEBUDDY.md](CODEBUDDY.md) — 面向 AI 编程工具的目录地图、配置配方、API 速查、约定与能力对照；[AGENTS.md](AGENTS.md) 为其他 AI 工具的精简兼容入口。

## 文档清单

| 编号 | 文档 | 内容 |
|---|---|---|
| 00 | [项目启动与边界](docs/00-项目启动与边界.md) | 业务目标、终极功能、In/Out scope、成功标准、运行入口 |
| 01 | [技术选型](docs/01-技术选型.md) | 候选方案对比、依赖清单、反选论证、撤销条件 |
| 02 | [总体架构](docs/02-总体架构.md) | 模块图、进程模型、请求链路、目录结构 |
| 03 | [模块边界审查](docs/03-模块边界审查.md) | 依赖方向、接口契约、数据归属、变更半径 |
| 04 | [配置与Schema引擎](docs/04-配置与Schema引擎.md) | Collection/Field/Global 模型、字段类型、配置解析 |
| 05 | [数据层设计](docs/05-数据层设计.md) | 通用 documents 表、索引、关系、迁移、事务 |
| 06 | [Local与REST_API](docs/06-Local与REST_API.md) | Repository 接口、REST 路由、查询参数、错误码 |
| 07 | [Admin_UI生成](docs/07-Admin_UI生成.md) | SPA + rust-embed、schema→UI 映射、列表/编辑视图 |
| 08 | [认证与访问控制](docs/08-认证与访问控制.md) | JWT+Argon2、三级访问控制、角色模型 |
| 09 | [Hooks与生命周期](docs/09-Hooks与生命周期.md) | Hook 点、执行顺序、事务边界、错误处理 |
| 10 | [媒体与上传](docs/10-媒体与上传.md) | 文件存储、图片处理、媒体权限 |
| 11 | [版本与草稿](docs/11-版本与草稿.md) | versions 表、draft/publish、预览 |
| 12 | [高级特性](docs/12-高级特性.md) | GraphQL、多语言、插件、排序、实时预览（L5） |
| 13 | [部署与端口规范](docs/13-部署与端口规范.md) | 6500/9500 端口段、cloudflared、启动脚本集成 |
| 14 | [测试策略](docs/14-测试策略.md) | 单元/集成/API/UI/安全测试与验证命令 |
| 15 | [Wave路线图与风险](docs/15-Wave路线图与风险.md) | Wave 1-5、轮次控制、风险清单、未验证项 |
| 16 | [依赖调研](docs/16-依赖调研.md) | crates.io 实测数据、引入决策、体积/收益判断 |
| 17 | [安全用例清单](docs/17-安全用例清单.md) | 自动化回归覆盖、手工用例、已知安全边界 |
| 18 | [部署与运维手册](docs/18-部署与运维手册.md) | 端口/目录、环境变量、迁移、控制脚本、代理域名、回滚 |
| 21 | [插件系统](docs/21-插件系统.md) | 可选能力插件化、字段/Global/head/transform 贡献、内置插件与后台开关 |
| 22 | [开源发布清单](docs/22-开源发布清单.md) | 许可证、CI、隐私清理、构建与安全检查 |

## 设计取舍

- **只做核心机制**：集合、全局、字段、区块、权限、Hooks、版本，不追求插件市场和 Next.js 生态。
- **配置驱动**：业务模型写在 `content.toml`，加集合/字段/区块通常不改 Rust；需要逻辑时用 Hooks 或插件。
- **单二进制**：Admin 是独立的 Vue 3 SPA，构建后嵌进二进制；不绑定 SSR 框架，一个进程同时带前端和 API。
- **默认轻量**：libSQL/SQLite 起步，单机可跑；需要时再换数据库或加代理。

## 为什么不用 Payload

不是 Payload 不好，而是它会把 Node.js / Next.js / npm 整套生态带进来；Cratel 想要的是「一个二进制 + 一个 TOML + 一个 SQLite 文件」，让没基础的用户和 AI 少碰运行时。

- **运行时更轻**：发布版单二进制，Admin 已嵌入，运行时不需要 Node；数据库就是本地 SQLite 文件。
- **更适合 AI 许愿**：集合/字段/区块用 `content.toml` 定义，页面用 MiniJinja 模板；AI 主要改配置和模板，`cratel config check` 提前校验，不用生成 React/Next 代码。
- **部署备份简单**：单进程 + 一个 `cms.db`，备份就是拷文件；不用维护 Node 进程、Next 构建和 npm 依赖升级。
- **出错面更小**：没有 Node 依赖树；Rust 编译期检查能挡住类型/借用问题。代价是首次编译慢、工具链更重，所以发布版直接给二进制。
- **中文和零基础优先**：文档、Admin、错误提示都是中文语境；Payload 更成熟、生态更大，复杂内容团队仍可能更合适。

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
