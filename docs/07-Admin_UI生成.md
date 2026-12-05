# 07 — Admin UI 自动生成

> 对应 Payload 的 Admin Panel："auto-generated React UI that matches the shape of your data"。

## 方案：独立 SPA + rust-embed 嵌入

选型反选论证见 `01-技术选型.md`。要点：
- Admin 是独立前端工程（`cratel/admin/`），构建产物为静态文件。
- Rust 用 `rust-embed` 在编译期嵌入；开发期 feature flag 从磁盘读取（`admin_dev`）。
- 前端只消费 REST API，不直连数据库。

## schema → UI 映射

后端在启动时提供一个只读端点（供 Admin 渲染）：

```
GET /api/_schema
{
  "collections": [
    {
      "slug": "posts",
      "labels": { "singular": "文章", "plural": "文章" },
      "fields": [
        { "name": "title", "type": "text", "label": "标题", "required": true },
        { "name": "body", "type": "rich_text", "label": "正文" }
      ],
      "admin": { "useAsTitle": "title", "defaultColumns": ["title", "createdAt"] }
    }
  ],
  "globals": [...]
}
```

前端按 `type` 查"字段类型 → 控件"映射表渲染表单：

| Field 类型 | Admin 控件 | 优先级 |
|---|---|---|
| Text / Textarea | input / textarea | P0 |
| Number | input[type=number] | P0 |
| Boolean | checkbox / switch | P0 |
| Date | date picker | P0 |
| Select | select / radio | P0 |
| RichText | 简易 Markdown 编辑器（P1），富文本编辑器（P2） | P1 |
| Relationship | 关联文档选择器 | P1 |
| Upload | 文件上传 + 预览 | P2 |
| Group / Array | 嵌套表单组 | P2 |
| Json | JSON 编辑器（textarea） | P1 |

## 必须实现的视图

| 视图 | 内容 | 优先级 |
|---|---|---|
| 登录页 | 用户名/密码登录 | P1 |
| Collection 列表页 | 表格、分页、搜索（`listSearchableFields`）、排序、`useAsTitle` 链接 | P0 |
| 文档编辑页 | 按 fields 渲染表单、保存、删除 | P0 |
| Global 编辑页 | 单例表单 | P0 |
| 导航侧栏 | 按 `admin.group` 分组、`hidden` 隐藏 | P0 |
| 404 / 错误页 | 错误提示 | P1 |

## 从 Payload `admin` 配置映射的项

| Payload 配置项 | 本项目支持 | 优先级 |
|---|---|---|
| `useAsTitle` | 是 | P0 |
| `defaultColumns` | 是 | P0 |
| `hidden` / `group` | 是 | P0 |
| `description` | 是 | P1 |
| `pagination.defaultLimit` / `limits` | 是 | P0 |
| `listSearchableFields` | 是 | P1 |
| `preview` / `livePreview` | 否（L5） | L5 |
| `components.*` 自定义 React 组件 | 否（不复刻生态） | Out |
| `orderable` 拖拽排序 | L5 | L5 |

## 技术边界（已确认 2026-11-29）

- 前端框架：**Vue 3 + Vite + TypeScript**（已锁定）。
- 不做 SSR（反选见 `01-技术选型.md`）。
- 富文本初期用 Markdown `textarea`，不引入重型编辑器。

## 前端目录与构建（规划）

```
admin/
├── package.json
├── vite.config.ts
├── tsconfig.json
├── index.html
└── src/
    ├── main.ts
    ├── App.vue
    ├── api/client.ts        # REST 客户端封装
    ├── views/               # CollectionList.vue / DocumentEdit.vue / GlobalEdit.vue / Login.vue
    └── components/fields/   # TextField.vue / NumberField.vue / SelectField.vue ... （按 type 注册表映射）
```

构建命令（在 `admin/` 下）：

```bash
npm install
npm run build        # 产物 admin/dist/
```

Rust 侧用 `rust-embed` 指向 `admin/dist/`；开发期用 feature flag `admin_dev` 从磁盘读取。

## 反选记录

- **不选 SSR（Askama/Tera）**：复杂控件（富文本、关系选择、上传）用模板手写成本高。
- **不选 React**：用户无 React 偏好，Vue 3 模板更直观、更轻。
- **不选无构建原生 JS**：字段类型增多后组件化不足，维护成本高。

## 资料来源

- Payload Admin Panel 定义：<https://payloadcms.com/docs/getting-started/what-is-payload>（"auto-generated React UI that matches the shape of your data and extends with your own components"，访问 2026-11-29）
- Payload `admin` 配置项清单：<https://payloadcms.com/docs/configuration/collections>（访问 2026-11-29）
