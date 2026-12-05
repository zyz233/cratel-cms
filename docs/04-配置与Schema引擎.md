# 04 — 配置与 Schema 引擎

> 对应 Payload 的 Config / Collection Configs / Fields。来源见文末。

## 配置入口（双入口）

```rust
// 入口 1：Rust builder（类型安全）
let config = Config::builder()
    .collection(Collection::new("posts")
        .field(Field::text("title").required(true))
        .field(Field::rich_text("body"))
        .access(Access::authenticated()))
    .build()?;
```

```toml
# 入口 2：cms.toml（免编译改配置）
[[collections]]
slug = "posts"
[[collections.fields]]
name = "title"
type = "text"
required = true
```

两种入口最终归一化为同一个 `Config` 结构。TOML 入口适合快速试配置；Rust builder 适合需要 hooks / access 函数的场景（函数无法用 TOML 表达）。

## Collection 配置模型

对标 Payload Collection 顶层配置项，规划字段如下（必填仅 `slug` + `fields`）：

| 字段 | 类型 | 说明 | 优先级 |
|---|---|---|---|
| `slug` | String | 唯一标识，URL 友好 | P0 |
| `fields` | Vec<Field> | 文档结构定义 | P0 |
| `timestamps` | bool | 自动 `created_at`/`updated_at`，默认 true | P0 |
| `admin` | AdminConfig | 后台显示配置 | P0（最小） |
| `access` | AccessRule | 访问控制 | P1 |
| `auth` | AuthConfig | 启用认证能力 | P1 |
| `hooks` | HookConfig | 生命周期回调 | P1 |
| `versions` | VersionsConfig | 版本控制 | P2 |
| `upload` | UploadConfig | 文件上传集合 | P2 |
| `orderable` | bool | fractional indexing 排序 | L5 |
| `graphql` | bool / GraphQLConfig | GraphQL 配置 | L5 |
| `custom` | Value | 插件扩展位 | L5 |
| `indexes` | Vec<Index> | 复合索引 | P1 |
| `trash` | bool | 软删除 | P2 |

## Field 类型系统

Payload 官方 Fields 页未在本规划核对范围内，以下为基于 Collection 文档出现类型的规划清单，**完整类型清单待开发前二次核对官方文档**：

| 类型 | Rust 变体 | 说明 | 优先级 |
|---|---|---|---|
| 文本 | `Text` | 单行文本 | P0 |
| 数字 | `Number` | 数值 | P0 |
| 布尔 | `Boolean` | 开关 | P0 |
| 日期 | `Date` | 时间戳 | P0 |
| 选择 | `Select` | 枚举选项 | P0 |
| 多行文本 | `Textarea` | 长文本 | P0 |
| 富文本 | `RichText` | HTML/Markdown | P1 |
| 关系 | `Relationship` | 指向其他 Collection | P1 |
| 上传 | `Upload` | 指向媒体集合 | P2 |
| JSON | `Json` | 任意结构 | P1 |
| 分组 | `Group` | 嵌套字段 | P1 |
| 数组 | `Array` | 重复字段块 | P2 |
| 虚拟 | `Virtual` | 计算字段 | L5 |
| Join | `Join` | 反向关系（beta 特性） | L5 |

每个 Field 的通用属性：`name`、`label`、`required`、`default_value`、`unique`、`admin`（显示配置）、`access`（字段级权限）。

## Global（单例）

```rust
Global::new("site_settings")
    .field(Field::text("site_title"))
    .field(Field::text("footer_text"));
```

存储为 documents 表中 `collection = "__global__site_settings"` 且 `doc_id` 固定的一条记录；REST 路由为 `GET/PATCH /api/globals/:slug`。

## 配置校验（schema 模块职责）

启动时执行，失败则拒绝启动并输出明确错误：

- slug 唯一性、命名合法性（URL 友好）
- Relationship 指向的 Collection 存在
- 字段 `name` 在同一 Collection 内唯一
- `required` 与 `default_value` 不冲突
- Upload 字段指向的集合必须配置了 `upload`

## 字段值表示

- 动态字段值用 `serde_json::Value` 承载。
- 已知高频字段（如 `title`）可通过配置声明为"索引字段"，在通用表里有独立列（见 `05-数据层设计.md`），兼顾类型安全与查询性能。

## 资料来源

- Payload `What is Payload?`：<https://payloadcms.com/docs/getting-started/what-is-payload>（访问 2026-11-29）
- Payload `Collection Configs`：<https://payloadcms.com/docs/configuration/collections>（访问 2026-11-29），其中确认了必填项 `slug`/`fields`、`timestamps` 默认生成 `createdAt`/`updatedAt`、以及 `admin`/`access`/`auth`/`hooks`/`versions`/`upload`/`orderable`/`graphQL`/`custom`/`indexes`/`trash` 等配置项
- **待确认**：完整 Field 类型清单需访问 <https://payloadcms.com/docs/fields/overview> 核对（本规划未获取该页）
