# 09 — Hooks 与文档生命周期

> 对应 Payload Collection 的 `hooks` 配置项（"Collection Hook 入口，用于在文档生命周期中执行自定义逻辑"）。

## Hook 点

| Hook | 触发时机 | 典型用途 | 优先级 |
|---|---|---|---|
| `beforeValidate` | 字段校验前 | 规范化输入、自动填充字段 | P1 |
| `beforeChange` | 校验后、写库前 | 计算字段、slug 生成 | P1 |
| `afterChange` | 写库后 | 触发通知、清理缓存、写版本 | P1 |
| `beforeDelete` | 删除前 | 阻止删除、级联准备 | P2 |
| `afterDelete` | 删除后 | 清理关联文件 | P2 |
| `beforeRead` | 读取后返回前 | 数据脱敏 | P2 |
| `afterRead` | 序列化前 | 字段加工 | P2 |

> **待确认**：Hook 名称与触发顺序需对照 Payload 官方 Hooks 文档核对（本规划未获取该页）。

## 执行顺序（创建文档）

```
beforeValidate → schema 校验 → beforeChange → repository 写入（事务）
→ afterChange → 返回
```

读取：
```
repository 读取 → document access check → beforeRead → field access 过滤 → afterRead → 序列化
```

## 事务边界（关键决策）

| 决策 | 选择 | 理由 |
|---|---|---|
| before hooks 在事务内还是外 | **事务外**（P1 默认） | hook 可能调用外部服务，放事务内会拉长锁持有时间 |
| after hooks 失败是否回滚数据 | **不回滚**，记录错误日志 | 主操作已成功，回滚会造成"看起来失败但数据已改"的混乱 |
| beforeChange 修改的数据 | 生效并写库 | 这是 hook 的设计目的 |

撤销条件：若实测发现"after hook 失败导致数据不一致"频发，改为事务内 hook + 补偿机制。

## 注册方式

```rust
collection.hooks(HookConfig {
    before_change: vec![Arc::new(slug_hook)],
    after_change: vec![Arc::new(index_refresh_hook)],
    ..Default::default()
});
```

Hook 是 `Arc<dyn Fn(&mut Document, &RequestContext) -> Result<()> + Send + Sync>`，可挂在 Collection 级（规划中暂不做字段级 hook）。

## 错误处理

- Hook 返回 `Err`：`before*` 类中止操作返回错误；`after*` 类记录日志但操作成功。
- 日志字段：timestamp、collection、doc_id、hook 名、耗时、错误（若有）。

## 资料来源

- `hooks` 配置项：<https://payloadcms.com/docs/configuration/collections>（访问 2026-11-29）
- 生命周期设计：基于 Payload Hooks 概念的 Rust 化设计，**具体 hook 顺序待官方 Hooks 文档核对**
