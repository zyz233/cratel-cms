# cratel — AI 编程工具上手指南

> 面向 AI 编程助手的项目契约文件。目标：让工具在最少探索成本下正确修改本项目。
> 详细设计见 `docs/`；本文只保留**必须知道的约定、命令、配方和边界**。

## 1. 一句话定位

配置驱动的 Cratel CMS：axum + libSQL + Vue 3 SPA，单二进制部署。参考 Payload 的集合 / 全局 / 字段 / 区块 / 权限 / Hooks / 版本模型，并带服务端模板渲染（`GET /site/{slug}`）。不照搬 Payload 生态：不做 Next.js 集成，GraphQL 只作为可选插件。SEO、统计、搜索、多语言等也是插件，`Config::new()` 默认不启用。

## 2. 快速命令

工作目录：仓库根目录

```bash
cargo test                       # 全量单元测试
cargo clippy -- -D warnings      # 严格 lint
cargo build                      # 开发二进制 ../target/debug/cratel
cargo build --release            # 发布二进制（Admin 嵌入）
cd admin && npm run build        # 前端构建；最低 Node 26.13.1，更高稳定版也可
./start.sh                       # 开发启动（:6502，自动构建前端）
# 生产：用 systemd 或你自己的进程管理器启动 release 二进制
```

Node 版本：`.nvmrc` 默认 26.13.1，更高稳定版也可；非交互 shell 需显式把 Node bin 加 PATH（例如 `export PATH=$HOME/.nvm/versions/node/v26.13.1/bin:$PATH`）。TypeScript 固定 5.9.3（TS 7 与 vue-tsc 不兼容，不要升级）。

本地入口：后台 <http://127.0.0.1:6502/>；管理员密码由 `CMS_ADMIN_PASSWORD` 指定；`./start.sh` 会生成初始密码并写入 `.env.dev`，直接 `cargo run` 未设置时生成一次性随机密码；示例首页 <http://127.0.0.1:6502/site/home>。

## 3. 目录地图

| 路径 | 职责 | 改动频率 |
|---|---|---|
| `src/config/mod.rs` | `Collection` / `Global` / `Field` / `FieldType` / `BlockDefinition` / `Config` builder | 高 |
| `src/schema/mod.rs` | 配置校验（slug、重复字段、关系、blocks 引用） | 中 |
| `src/repository/mod.rs` | documents / doc_fields / versions 表；CRUD、Globals upsert | 中 |
| `src/migration.rs` | 版本化迁移（001/002/003）与 CLI | 低 |
| `src/api/mod.rs` | REST handlers、权限、关系填充、上传、版本、列表查询 | 高 |
| `src/site.rs` | 官网 HTML 渲染：Globals + pages.blocks | 中 |
| `src/access/` `src/auth/` `src/hooks/` | 权限规则、JWT+Argon2、生命周期钩子 | 低 |
| `src/main.rs` | 配置加载 + 管理员种子 + 路由注册 | 高 |
| `admin/src/views/` | Home / Login / CollectionList / DocumentEdit / GlobalEdit / MediaLibrary / SystemSettings | 中 |
| `admin/src/components/` | FieldControl / BlockEditor / registry（自定义组件注册） | 中 |
| `src/notify.rs` | 留言 SMTP 邮件通知（配置 Global + 异步发送） | 中 |
| `src/isolation.rs` | 前后台端口隔离中间件（`CMS_DUAL_PORT=1`） | 中 |
| `src/static_files.rs` | Admin SPA / API fallback + `/assets/{path}` 静态资源 | 中 |
| `static/` | 静态资源，通过 `/assets/` 访问 | 低 |
| `deploy/pingora-proxy.example.rs` | Pingora 单/双端口代理示例（优先） | 低 |
| `deploy/nginx-dual-port.conf.example` | 前后台双域 nginx 示例（可选兜底） | 低 |
| `docs/` | 00-21 设计、安全、部署、区块官网、插件、框架对照 | 参考 |

## 4. 数据模型（关键约定）

- `documents` 表：`collection` + `doc_id` + `data`(JSON) + `status` + `created_by/updated_by`。**不要改表结构**：增删字段只是改 JSON。
- `doc_fields` 表：标量字段索引（value_text / value_num），由 repository 自动维护，供 `?field=value` 过滤使用。数组/对象不建索引。
- `versions` 表：`?draft=true` 保存草稿，publish 写回 documents。
- Globals：存在 `documents` 中，保留 collection = `_globals`，`doc_id` = global slug，每例一行。
- 所有 REST 响应路径统一返回 camelCase 元字段：`id` / `createdAt` / `updatedAt`；Globals 返回纯数据对象。

## 5. 配置配方（AI 最常做的 6 件事）

### 5.1 新增集合

在 `content.toml` 中声明：

```rust
let books = Collection::new("books")
    .label("图书")                       // 中文显示名，前端优先显示 label
    .field(Field::new("title", FieldType::Text).required().label("书名"))
    .field(Field::new("author", FieldType::Relationship).relation("users"))
    .use_as_title("title")
    .access(CollectionAccess::new().read(AccessRule::Anyone));
// 然后 Config::new().collection(books)
```

需要初始数据时加 `async fn seed_books(repo: &Repository)`，并在 `main()` 里调用。前端无需改动：列表/表单按 schema 自动生成。

### 5.2 新增字段类型

按顺序改 5 处，缺一不可：

1. `src/config/mod.rs`：`FieldType` 枚举加变体。
2. `src/config/mod.rs`：`Field` 的 builder（`Field::new(...).xxx()`）。
3. `src/schema/mod.rs`：若需 relation/options/blocks 校验，补进 `validate_relations` / `validate_*`。
4. `admin/src/components/FieldControl.vue`：加控件分支；可选 `registry.ts` 注册自定义控件。
5. `src/site.rs`：若官网要渲染该字段，加处理分支。

### 5.3 新增区块（首页/页面）

1. `BlockDefinition::new("camelCaseSlug").label("中文").field(...)`（block slug 允许驼峰，因为不进 URL）。
2. `Config::block(...)` 注册；如需限制，在 `Field::new("blocks", FieldType::Blocks).blocks(vec![...])` 里列出 slug。
3. `src/site.rs` 的 `render_block` 加 `match` 分支，注意 HTML 转义与 `safe_url`。
4. 前端零改动：`BlockEditor.vue` 按区块 fields 自动生成表单。要定制编辑 UI 时用 `registerBlockRenderer(slug, Component)`。

### 5.4 新增 Global

`Global::new("slug").label("中文").field(...)` → `Config::global(...)` → 在 `seed_globals` 加默认数据。若官网需要消费，在 `src/site.rs` 用 `load_global(state, "slug").await` 读取。写权限默认仅 admin，可用 `.access(CollectionAccess)` 覆盖。

### 5.5 新增 API

`src/api/mod.rs` 加 handler（返回 `ApiResult<...>`，错误用 `not_found/bad_request/unauthorized/forbidden/internal_error`）→ `src/main.rs` 注册路由（注意 `/api/globals/{slug}` 等静态段优先于 `/api/{collection}/{id}`）→ `admin/src/api/client.ts` 加方法。

### 5.6 新增 Admin 页面

`admin/src/views/X.vue` → `admin/src/router.ts` 注册路由（需要登录加 `meta: { requiresAuth: true }`）→ `admin/src/App.vue` 侧边栏加入口。

### 5.7 新增插件（可选能力）

在 `src/plugins/x.rs` 用 `Plugin::new("x").label(...)` 构造，按需 `.field(collection, field)` / `.global(global)` / `.head(renderer)` / `.transform(renderer)`（渲染前改写页面数据，用于 i18n），在 `src/plugins/mod.rs` 导出。用户通过 `Config::plugin(x::plugin())` 显式启用；需要在启动时 `config.apply_plugins()`。插件路由在 `main.rs` 用 `config.has_plugin("x")` 条件注册，且必须注册在 `.layer(Extension(...))` 之前。插件为构建期静态配置（与 Payload 一致），Admin「系统配置」页只读展示已启用插件，无运行时开关；启用或禁用需改 `main.rs` 后重启。详见 `docs/15`。

## 6. API 速查

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/_schema` | collections / globals / blocks / plugins，前端据此生成 UI |
| POST | `/api/auth/login` | body `{email, password}` → `{token, user}` |
| GET | `/api/auth/me` | Bearer token |
| POST | `/api/auth/change-password` | `{current_password?, new_password, user_id?}`；自己改需当前密码，admin 可重置他人 |
| GET | `/api/{collection}` | `?limit&page&sort=-field&depth=1&q=关键词&{field}=value` |
| POST | `/api/{collection}` | JSON 对象 |
| GET | `/api/{collection}/{id}` | `?version=...&depth=1` |
| PATCH | `/api/{collection}/{id}` | 合并更新；`?draft=true` 存草稿 |
| DELETE | `/api/{collection}/{id}` | 204 |
| POST | `/api/{collection}/upload` | multipart 字段名 `file` |
| GET | `/media/{doc_id}` | 走集合 read 权限，长缓存 |
| GET/POST | `/api/{collection}/{id}/versions[/...]` | 版本列表 / 读取 / 发布 |
| GET/PATCH | `/api/globals/{slug}` | 单例读（默认公开）/ 写（默认 admin） |
| GET | `/site/{slug}` | 公开官网 HTML |
| GET | `/news` | 新闻列表：`?category=&page=`，每页 9 条 |
| GET | `/news/{slug}` | 新闻详情：正文/上下篇/相关/JSON-LD |
| GET | `/sitemap.xml` / `/robots.txt` | 站点地图与抓取规则（`CMS_SITE_URL`） |

## 7. 约定与禁忌（会踩坑的地方）

1. **slug 规则**：collection/global 只允许小写字母、数字、下划线、连字符，且两者不能重名；block slug 允许驼峰但必须字母开头。
2. **显示名**：集合和 Global 用 `.label("中文")`；前端一律 `label || slug` 回退。不要改 slug 来"顺便汉化"，slug 是路由/API 契约。
3. **权限默认值**：`CollectionAccess::default()` 全为 `Anyone`（不安全），新集合必须显式设置 access；`Global` 默认「公开读 / admin 写」。
4. **私有字段**：密码等字段必须 `.private()`，否则会出现在 REST 响应里。
5. **官网输出**：所有文本走 `escape()`；图片/链接走 `safe_url()`（只允许 `/`、`http://`、`https://`）。不要在 `site.rs` 里拼接未净化的用户输入。
6. **不要直接操作 SQL 改 documents**：用 repository 方法，否则 doc_fields 索引会与 JSON 不一致。
7. **前端构建最低 Node 26.13.1**，更高稳定版也可；TypeScript 不要升到 7。
9. **生产部署**：未经用户明确同意，不要推送到生产服务器。
10. **插件构建期静态配置**：插件只在 `main.rs` 中 `.plugin(...)` 显式启用，启动时 `apply_plugins()` 一次性合并。Admin「系统配置」只读展示，无运行时开关；`/api/_plugins` 路由不存在。搜索路由按 `config.has_plugin("search")` 条件注册。
11. **新增组合区块（用户/AI 项目层）**：只改 `content.toml` 加 `[[blocks]]` + 写 `templates/blocks/{slug}.html`，**不改 Rust**。模板里 `block` 是当前区块（`{{ block.字段名 }}`），`page` 才是整页——`render_block()` 有两个独立参数，别把整页当区块传（曾导致区块内容全空）。数组字段用 `{{ block.itemsJson | json_parse }}` 遍历（框架注册的过滤器）。`config check` 只校验 `block.xxx` 引用，不误报 Jinja 语法/循环变量；字段名写错会明确提示。完整许愿 SOP + 组合区块配方见 [wish-workflow](https://github.com/zyz233/wish-workflow)。
12. **框架核心只内置 4 个原子区块**（text/rich-text/image/video）；hero/featureGrid/timeline 等组合区块属于项目层，由 AI 按需定义，不进框架默认配置。
12. **列表查询走 SQL 分页**：`api::list()` 无 `q` 时调用 `repo.query()`，过滤/排序/计数/分页全部下推到 SQLite（走 `doc_fields` 索引），不再全表读取；仅 `q` 搜索走内存路径（递归 JSON 无法下推）。新增通用查询能力改 `repository/mod.rs::query()`，所有项目受益。Owner 规则下推为 `created_by = ?`。文本字段排序按 `value_text` 字典序、数值字段按 `value_num`，不要对文本做 `CAST AS REAL`（中文会变 0）。
14. **FTS5 全文搜索暂不实施**：SQLite FTS5 默认分词器不支持中文，trigram 分词器对 2 字词无法命中，而中文搜索词多为 2 字。当前 `q` 走内存递归 JSON 匹配，实测千条以内 <2ms，足够用。若将来要上 FTS，需引入 ICU 分词器或中文分词库，届时再评估。
15. **版本历史有上限**：每个文档最多保留 50 个草稿版本（`MAX_VERSIONS_PER_DOC`），`create_version` 插入后用 `rowid` 倒序裁剪最旧的（`versions` 表无自增列，ULID 同毫秒内字典序乱序，不能用 `version_id` 排序）。`list_versions` 也按此上限返回。
16. **关系填充已批量化 + 递归 depth**：`populate_relations_batch()` 先用 `repo.find_by_ids()` 一次加载当前层所有关联文档（替代 N+1），再按 depth 逐层展开。`visited` 防循环引用；递归后需把 `next_level` 的最终结果回写到父文档（第一层插入的是 clone）。`?depth=N` 现在真正展开 N 层（原来只做单层）。`get_one` 和 `list` 都支持。
17. **Globals 批量加载**：`site.rs` 用 `repo.list_globals()` 一次查回所有全局配置（原来每个 global 单独查一次）。`load_all_globals()` 失败时记 `eprintln!` 日志，不再静默返回空。
18. **图片变体生成不阻塞 Tokio worker**：`api::build_image_variants` 把 CPU 密集的解码/缩放/编码拆到 `encode_image_variants()`，用 `spawn_blocking` 执行；磁盘写入仍是异步。`site.rs` 的新闻/sitemap 查询与 `plugins/search.rs` 的 DB 查询失败时也都加了 `eprintln!` 日志，消除静默失败。
19. **字段索引批量写入**：`repository::build_field_index_insert()` 把文档标量字段的索引行合并成一条多值 INSERT，替代逐字段 `tx.execute`，create/update/publish 三处共用。
20. **上传安全与回滚**：`verify_magic_bytes()` 校验 jpeg/png/gif/webp 的文件头签名，防止伪装 Content-Type（其他类型跳过）；最终 `update_with_actor` 失败时回滚数据库记录 + 主文件 + 变体文件，避免孤儿文件。
21. **重启陷阱**：`cargo test` 只编译测试二进制，不更新 `target/debug/cratel`。改完代码验证 HTTP 行为前，必须先 `cargo build` 并确认二进制时间戳更新，再用 `kill -9 <pid>` 彻底杀掉旧进程（旧进程会继续绑定 6502，导致新二进制启动失败但不报错到前台）。
22. **安全修复要点**：
    - **提权防护**：`users.roles`/`password_hash` 加 `write_access(admin)`；`validate_write_access` 对 auth 集合的 `roles` 强制仅 admin 可写（即使配置遗漏也安全）。匿名带 roles 注册返回 403。
    - **字段脱敏统一**：`strip_restricted_fields()` 统一处理 private + read_access，`document_to_json`/`version_to_json`/`get_global` 共用。版本接口不再绕过读权限；SMTP 密码标记 private 不回显。
    - **删除清理**：`repo.delete()` 同事务删 versions；API 删除额外清理上传文件和变体。
    - **唯一性**：`find_by_field` 同时匹配 `value_text` 和 `value_num`，修复 Number 字段唯一性失效（TOCTOU 竞态仍为已知限制，需 DB 唯一约束才能根治）。
    - **登录限流**：按邮箱记录失败次数，5 次后锁定 900 秒，返回 429；成功清除。`AppState.login_attempts` 为进程内状态。
    - **认证采用 Payload session 风格**：JWT claims 精简为 `sub/sid/iat/exp`（105 字节，不含 roles/ver）。用户文档新增 `sessions` 映射（session_id → 过期时间戳），登录时写入并清理过期项，登出时删除对应 session。验证流程：JWT → sid → 查用户 → 检查 session 有效 → roles 从 DB 实时读取。HTTP-only cookie（`cms_session`，`SameSite=Lax`）为主，Bearer 兼容。前端移除 localStorage token，路由守卫改用 `/api/auth/me` 检查，所有 fetch 带 `credentials:'include'`。登出立即生效（旧 token 401）。
    - **用户管理权限**：auth 集合的 list/get/create/update/delete 在 API 层强制 admin（`require_auth_admin`），即使 `content.toml` 漏配 access 也不能由普通用户读列表或删用户；用户表单密码只允许 admin，普通用户改自己密码走 `/api/auth/change-password`。
    - **修改密码**：`POST /api/auth/change-password`；自己改需 `current_password`，admin 可带 `user_id` 重置他人。改密后清空 `sessions`，自己改时只保留当前 `sid`；管理员重置他人会强制对方退出。用户表单的 `password` 只允许 admin 提交，后端 `take_password_field()` 负责 hash 成 `password_hash` 并移除明文；`password_hash` 不出现在表单和响应里。
    - **唯一性 TOCTOU（已根治）**：`AppState.write_lock`（`Arc<tokio::sync::Mutex<()>>`）；create/update/publish 中 `validate_unique` 与写入在同一临界区。单进程部署足够；多进程需 DB 唯一约束。
    - **邮件/CSS 注入**：邮件主题剥离 CRLF + 限长；CSS `url()` 用 `css_url()` 专用转义（HTML 实体在 CSS 里会还原），`num_text` 只接受数字。
    - **版本发布校验**：`publish_version` 前复用 `validate_write_access`/`validate_required`/`validate_unique`。
23. **libSQL 连接优化**：
    - `Repository::open_with_config(path, &DbConfig)`：`DbConfig.read_conns` 控制只读连接池大小（0=单连接，默认），`DbConfig.pragma_tuning` 控制 PRAGMA 调优（默认 true）。`Repository::open()` 保留，内部走默认配置。
    - PRAGMA（文件库）：`journal_mode=WAL` + `synchronous=NORMAL` + `cache_size=-64000`（64MB）+ `temp_store=MEMORY` + `busy_timeout=5s`。WAL 是数据库级持久设置，崩溃最多丢最后几个事务；`synchronous=NORMAL` 只在 WAL 下设置。
    - 读写分工：所有写事务（create/update/delete/upsert_global/create_version/publish_version）与迁移固定走写连接 `conn`；11 处只读 `.query()` 走 `read_conn()` 轮询池（`AtomicUsize` round-robin）。写操作仍由 `AppState.write_lock` 串行化，不引入写写竞争。
    - **内存库陷阱**：libsql `:memory:` 每个 `connect()` 都是独立数据库，`open_with_config` 对内存库强制 `read_conns=0`，否则测试读写互相不可见。
    - 环境变量：`CMS_DB_READ_CONNS`（默认 0，建议生产设 2-4）、`CMS_DB_PRAGMA_TUNING`（默认 true，设 `0`/`false` 关闭）。
    - 验证：68 个测试通过（含 WAL 生效、调优关闭、跨连接读可见性、内存库单连接保护），release build 成功。
24. **传统配置文件体系**：
    - `src/app_config/mod.rs`：`AppConfig`（cms.toml 运行参数）+ `load_content_config`（content.toml 内容模型）。`Config` 及其字段结构本就支持 Deserialize，hooks / 渲染函数 `#[serde(skip)]`，因此 TOML 完整表达字段/权限/上传/区块，函数仍在 Rust。
    - 环境变量优先于文件：`apply_env_overrides()`；密钥（CMS_JWT_SECRET / CMS_ADMIN_PASSWORD）只走 env，不落文件。
    - 示例文件：`cms.toml.example`、`content.toml.example`（通用 4 集合 / 3 全局 / 4 区块）。
    - `CMS_CONTENT` 可指定内容模型文件路径；端口/SITE_URL 等从文件同步回 env 供 isolation/site 模块读取（启动阶段单线程，unsafe set_var 安全）。
    - 验证：`cargo test` 全量通过；实测启动（content.toml 配置）HTTP 200 且 schema 内容正确。

## 8. 能力清单与 Payload 对照

### 核心编辑体验

| 项 | 状态 | 说明 |
|---|---|---|
| Array / Group 结构化编辑 | **已实现** | `Field.sub_fields` + `ArrayControl.vue` / `GroupControl.vue`：增删行、上下移动、递归嵌套；统计条、特性项、导航、页脚链接已改为 Array |
| Relationship / Upload 选择器 | **已实现** | `RelationControl.vue`：从目标集合拉列表做下拉、单选/多选切换、上传后自动选中 |
| 媒体库页面 | **已实现** | `/media` 网格视图：上传、预览、删除、复制 ID；侧边栏「媒体库」入口，页内可切回表格视图 |
| RichText 编辑器 | **已实现** | `RichTextControl.vue`：Markdown 工具栏 + 实时预览；`site.rs` 同步渲染标题/列表/粗体/斜体/链接，兼容 Lexical JSON |
| 列表搜索/排序/过滤 UI | **已实现** | 列表页支持 `q` 全文搜索（跳过 private 字段）、字段等值筛选、单字段排序、分页 |

### 平台能力

| 项 | 状态 | 说明 |
|---|---|---|
| Draft/Publish Admin 流程 | **已实现** | 编辑页显示状态，支持「保存草稿 / 发布」；REST 响应返回 `status` |
| 版本历史 UI | **已实现** | 版本列表、载入草稿、发布；草稿不改变已发布内容 |
| 图片尺寸变体 | **已实现** | jpeg/png/webp 上传生成 thumbnail(320)/medium(800)，`/media/{id}?size=thumbnail` 读取，media JSON 记录 `sizes` |
| SEO 字段组 | **已实现** | `pages.meta` 为 Group（title/description/ogImage），官网输出 `og:*` 标签 |

### 进阶与插件

| 项 | 状态 | 说明 |
|---|---|---|
| 跨集合搜索 | **已实现（插件）** | `search` 插件提供 `/api/_search`，只搜公开集合并剔除 private 字段 |
| 统计代码注入 | **已实现（插件）** | `analytics` 插件提供 Global + head 注入 |
| 多语言 / 本地化 | **已实现（插件）** | `i18n` 插件 + transform 钩子，`?lang=` 覆盖标题与区块；未启用语言回退默认 |
| GraphQL | 未实现，规划为插件 | 按需注册路由，核心不带 |
| Live Preview | **已实现（框架默认）** | 编辑页面时始终显示「预览」入口；打开发布页，非草稿实时渲染 |
| 新闻列表 / 详情 | **已实现** | `/news` 栏目筛选与分页；`/news/{slug}` 正文、上下篇、相关、JSON-LD |
| sitemap / robots | **已实现** | `/sitemap.xml`、`/robots.txt`，域名由 `CMS_SITE_URL` 指定 |
| 邮件通知 | **已实现** | `email-settings` Global + 留言异步 SMTP 发送，未配置则跳过 |
| 前后台域隔离 | **已实现** | `CMS_DUAL_PORT=1` 双端口中间件 + Pingora/nginx 示例 |
| 用户角色管理 UI | 未实现 | 后端角色权限已有，UI 待补 |

### 后续改进方向

- 给 `/api/_schema` 的每个字段增加用途示例与推荐控件提示（`field_type` 已有），让工具无需读 Rust 源码即可生成正确配置。
- 提供 `cargo run -- scaffold collection|block|global <name>` 脚手架，减少手写配置出错。
- 提供机器可读的 OpenAPI 端点（如 `/api/_openapi`），方便工具生成 API 调用代码。
- 错误响应统一带 `error` / `message`（已具备）；新增错误时沿用，不要返回裸字符串。
- 每个配置配方保持"改哪几个文件"的固定顺序（见第 5 节），便于工具按图索骥。

## 9. 改动后的验证清单

```bash
cargo test
cargo clippy -- -D warnings
cd admin && npm run build
./start.sh
curl http://127.0.0.1:6502/api/_schema
curl http://127.0.0.1:6502/site/home
```

涉及权限/输出时，额外验证：未登录写操作返回 401、跨用户资源返回 403、`javascript:` URL 被过滤、`<script>` 被转义。
25. **服务启动纪律**：
    - **绝不要用 `cmd &` 直接启动服务**——会产生无 PID 文件的孤儿进程，导致旧进程持有失效 DB inode、登录报 "attempt to write a readonly database"。
    - 开发用 `./start.sh`；生产用 systemd 或你自己的进程管理器，确保只有一个进程持有 DB。
    - 脚本 PID 文件在项目目录内（`.cratel.pid`），`start` 会先读 PID 文件 + 端口检测 + 进程名兜底清理所有旧进程再启动。
    - PATH 陷阱：脚本内 `lsof` 用绝对路径 `/usr/sbin/lsof`（默认 PATH 不一定含 `/usr/sbin`）。同一条命令里 `export PATH` + `&` 后台任务时，`&` 后的命令会丢失 PATH——后台启动单独一条命令，后续验证用绝对路径工具。
