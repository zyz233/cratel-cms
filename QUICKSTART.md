# Quick Start — 从零到自定义站点

> 面向 AI / 氛围编程用户：**不需要会 Rust，不写一行 Rust 代码，不重新编译。**
> 先读 [`使用手册.md`](使用手册.md) 了解框架已实现的能力，避免重复开发。

## 0. 最省事：一条命令启动（推荐 AI / 新人）

clone 之后在项目目录执行：

```bash
./start.sh
```

脚本自动完成全部前置工作，无需手工记忆任何顺序：

| 步骤 | 脚本自动做的事 | 常见坑（脚本已规避） |
|---|---|---|
| 1 | 检查 Node / cargo，按 `admin/.nvmrc` 切到 Node 26.13.1（或更高稳定版） | 低版本 Node 装依赖可能导致 rolldown 原生绑定不兼容 |
| 2 | 从 `*.example` 生成 `cms.toml` / `content.toml` / `.env.dev`（随机 JWT 密钥） | 首次 clone 缺这些文件，release 会因无密钥拒绝启动 |
| 3 | `npm install` + `npm run build`，生成 `admin/dist` | dist 被 gitignore，未构建时 Admin 白屏 |
| 4 | `cargo build` + `config check` | — |
| 5 | 自动选空闲端口、启动、健康检查、打印下一步命令 | 固定端口可能被占 |

可用环境变量：`PORT=6503`（指定端口）、`SKIP_FRONTEND=1`（已有 dist 时加速）、`KEEP_RUNNING=1`（只构建不接管进程）、`AUTO_PORT=0`（禁用自动选端口）。

启动成功后，终端会打印创建"Hello 页面"的两条命令——**复制粘贴即可验证全链路**（登录拿 token → 建页面 → 访问 `/site/hello`）。

以下是手动步骤（需要理解每一步时再看）：

## 1. 准备

下载/编译框架二进制（或从发布页下载）：
```bash
cargo build --release
# 二进制：target/release/cratel
```

## 2. 创建项目目录

```bash
mkdir my-site && cd my-site
cp /path/to/cratel/cms.toml.example ./cms.toml
cp /path/to/cratel/content.toml.example ./content.toml
```

## 3. 配置（两个文件）

**`cms.toml`** — 运行参数：
```toml
[server]
port = 6502
[database]
path = "./cms.db"
read_conns = 2          # 生产建议 2-4
[upload]
dir = "./uploads"
[auth]
admin_email = "admin"
```

**`content.toml`** — 内容模型。示例已含：
- `users`（登录必需，auth=true，别删）
- `pages`（页面，含 blocks 字段）、`posts`（文章）、`media`（媒体库）
- `site-settings` / `nav` / `footer`（全局配置）
- 4 个基础区块：`text` / `rich-text` / `image` / `video`

**复制即可用**：后台有"页面"菜单，可创建页面、添加区块、前台 `/site/{slug}` 自动渲染。
按你的业务改集合和字段即可。字段类型见 `使用手册.md` 第 1.1 节。

## 4. 校验配置（AI 闭环关键）

```bash
cratel config check
```

- 输出 `"ok": true` → 配置正确
- 有问题 → 输出具体错误（文件/字段/修复提示），AI 可直接修正

这一步会校验：
- TOML 语法与字段
- schema 一致性（relation 指向、select options 等）
- `users` auth 集合存在
- 模板变量与字段一致

## 5. 启动

```bash
export CMS_JWT_SECRET='your-secret-at-least-16-chars'   # 必填
export CMS_ADMIN_PASSWORD='your-strong-password'        # 建议
cratel serve
```

启动时打印**有效配置摘要**，确认框架用了什么值：
```
cratel 0.1.0 running at http://localhost:6502
  配置: cms.toml=已加载 content=content.toml
  数据库: ./cms.db  读连接: 2  PRAGMA调优: 开
  内容模型: 4 集合 / 3 全局 / 4 区块  上传目录: ./uploads
```

> 如果 6502 被占用，`cratel serve` 会报绑定失败；用 `./start.sh` 会自动选空闲端口，或改 `cms.toml` / `CMS_PORT`。下面示例里的 `6502` 按实际地址替换。

## 6. 自定义区块 + 模板（A′ 核心）

### 6.1 框架仅内置 4 个基础区块
`text` / `rich-text` / `image` / `video` — 直接用即可，无需模板。
其他区块（如 hero、价格表、团队介绍）由 AI 按需定义 + 写模板。

### 6.2 在 `content.toml` 定义自己的区块
```toml
[[blocks]]
slug = "myHero"
label = "我的横幅"

[[blocks.fields]]
name = "title"
field_type = "text"
required = true

[[blocks.fields]]
name = "subtitle"
field_type = "text"
```

### 6.3 写模板（AI 生成）
创建 `templates/blocks/myHero.html`：
```html
<section class="hero">
  <h1>{{ block.title }}</h1>
  <p>{{ block.subtitle }}</p>
</section>
```

- 变量名 = `content.toml` 字段名（一一对应）
- 不写模板：该区块无输出（基础 4 个除外，它们有内置模板）
- 模板写错：`config check` 明确指出

**模板函数/过滤器速查**：
- `safe_url(字符串)` — 函数（不是过滤器！）用于安全 URL
- `{{ 值 | default("") }}` — 默认值
- `{{ 值 | replace("\n", "<br>") | safe }}` — 换行转 br（位置参数）
- `{{ safe_url(block.url) | safe }}` — 安全 URL + 不转义

### 6.3 自定义整页外壳与样式（可选）
```
templates/
├── layout.html       # 整页外壳，可用变量：title/description/head_extra/style/header/blocks/footer
├── style.css         # 替换内置 CSS；需在 layout.html 放 {{ style }} 插槽
└── blocks/
    └── myHero.html
```
示例 `templates/layout.html`：
```html
<!doctype html><html><head><title>{{ title }}</title><style>{{ style }}</style></head>
<body>{{ header }}<main>{{ blocks }}</main>{{ footer }}</body></html>
```
不提供这两个文件时，用框架默认外壳和内置样式。

### 6.4 短路由（可选）
在 `cms.toml` 配置哪些页面用短路径访问：
```toml
[site]
short_routes = ["about", "contact"]        # 注册 /about /contact
nested_short_routes = ["solutions"]        # 注册 /solutions/{slug}
```
路径即 `pages.slug`，无需改 Rust。

### 6.5 在页面里使用
在 Admin 后台编辑页面文档，添加 `myHero` 区块并填写字段 → 前台 `/site/{slug}` 立即按模板渲染。

## 7. 验证

```bash
curl http://localhost:6502/healthz        # {"status":"ok"}
curl http://localhost:6502/api/_schema    # 查看内容模型
```

登录 Admin：访问 `http://localhost:9501`（双端口模式）或同端口 `/admin`。

## 8. 常见任务

| 想做什么 | 怎么做 |
|---|---|
| 加集合 | `content.toml` 加 `[[collections]]` + 字段 → `config check` → 重启 |
| 加全局配置 | `content.toml` 加 `[[globals]]` + 字段 |
| 改官网样式 | 规划中：`templates/style.css` 覆盖 |
| 加 hooks | 需 Rust 重编译（框架扩展，普通用户不做） |
| 查看已实现功能 | 读 `使用手册.md` 第 1 节 |
| 出问题 | `config check` + `使用手册.md` 错误对照表 |

## 9. AI 自检清单（验收标准）

改造的验收标准是"AI 独立可用"：

1. ✅ AI 只读 `使用手册.md` + `QUICKSTART.md`，不看 Rust 源码
2. ✅ AI 写出 `cms.toml` + `content.toml` + 一个自定义模板
3. ✅ `cratel config check` 通过
4. ✅ 启动 → `/healthz` 200 → 登录成功 → Admin 能编辑 → 前台按模板渲染
5. ✅ 故意写错模板变量 → `config check` 报错 → AI 自行修复 → 通过
6. ✅ 全程不需要 Rust 知识、不需要 `cargo build`

**这就是"框架为 AI 设计"的验证方式。**
