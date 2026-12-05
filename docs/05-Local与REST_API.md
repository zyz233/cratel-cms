# 05 — Local API 与 REST API

> 对应 Payload 的 Local API / REST API。Local API 是 Payload 最优雅的设计，本项目保留。

## Local API（进程内）

Rust 侧直接调用函数，无 HTTP 开销、无序列化损耗（除字段值本身）：

```rust
let post = cms.local().create("posts", json!({"title": "hello"}))?;
let list = cms.local().find("posts", Query::new().where_eq("status", "published").limit(10))?;
let one  = cms.local().find_by_id("posts", &doc_id)?;
cms.local().update("posts", &doc_id, json!({"title": "new"}))?;
cms.local().delete("posts", &doc_id)?;
```

| 方法 | 说明 | 优先级 |
|---|---|---|
| `create` / `update` / `delete` | 增删改，走完整 service 链路（hooks + access） | P0 |
| `find` / `find_by_id` | 查询，支持 where / sort / limit / depth | P0 |
| `count` | 计数 | P1 |
| `duplicate` | 复制文档（受 `disableDuplicate` 控制） | P2 |
| `bulk_*` | 批量操作（受 `disableBulkDelete/Edit` 控制） | P2 |

## REST API（HTTP）

基础路径 `/api`，全部 JSON。

| 方法 | 路径 | 说明 | 优先级 |
|---|---|---|---|
| GET | `/api/:collection` | 列表（分页、过滤、排序） | P0 |
| POST | `/api/:collection` | 创建 | P0 |
| GET | `/api/:collection/:id` | 单条 | P0 |
| PATCH | `/api/:collection/:id` | 更新 | P0 |
| DELETE | `/api/:collection/:id` | 删除 | P0 |
| GET | `/api/globals/:slug` | 单例读取 | P0 |
| PATCH | `/api/globals/:slug` | 单例更新 | P0 |
| POST | `/api/auth/login` | 登录 | P1 |
| GET | `/api/auth/me` | 当前用户 | P1 |
| POST | `/api/auth/change-password` | 改自己的密码；admin 可带 `user_id` 重置任意用户 | P1 |
| POST | `/api/auth/logout` | 登出 | P1 |
| GET | `/api/:collection/:id/versions` | 版本列表 | P2 |

## 查询参数

| 参数 | 示例 | 说明 | 优先级 |
|---|---|---|---|
| `where` | `?where[status][equals]=published` 或简化 `?status=published` | 过滤；简化语法先做，Payload 完整语法放 后续 | P0 |
| `sort` | `?sort=-created_at` | 排序，`-` 降序；字段须 indexed | P0 |
| `limit` / `page` | `?limit=10&page=2` | 分页 | P0 |
| `depth` | `?depth=1` | 关系 populate 层级 | P1 |
| `select` | `?select=title,slug` | 字段裁剪 | P1 |
| `locale` | `?locale=zh` | 多语言 | 后续 |

> 当前支持简化 where（等值 / `in`）；完整 Payload where 语法未实现。

## 统一响应结构

```json
{
  "docs": [ { "id": "...", "title": "hello", "createdAt": "..." } ],
  "totalDocs": 42,
  "limit": 10,
  "totalPages": 5,
  "page": 2,
  "hasNextPage": true
}
```

单条返回文档对象本身；错误返回：

```json
{ "error": "VALIDATION_ERROR", "message": "field 'title' is required", "field": "title" }
```

## 错误码

| 码 | HTTP | 场景 |
|---|---|---|
| `VALIDATION_ERROR` | 400 | 字段校验失败 |
| `UNAUTHORIZED` | 401 | 未登录 |
| `FORBIDDEN` | 403 | access control 拒绝 |
| `NOT_FOUND` | 404 | 文档/集合不存在 |
| `CONFLICT` | 409 | unique 冲突 |
| `RATE_LIMITED` | 429 | 限流（可选） |
| `INTERNAL` | 500 | 未预期异常 |

## 幂等与并发

- POST 创建非幂等；PATCH 用 `If-Match: <updated_at>` 可做乐观锁（P2）。
- 删除为软删除（若 `trash: true`）或硬删除；重复删除返回 404。

## 资料来源

- Payload API 能力：<https://payloadcms.com/docs/getting-started/what-is-payload>（"Instant REST, GraphQL, and straight-to-DB Node.js APIs"）
- Local API 概念：同上页 "straight-to-DB Node.js APIs generated from your config"
- REST 响应与 where 语法以 `src/api` 为准。
