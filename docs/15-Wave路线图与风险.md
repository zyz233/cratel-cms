# 15 — Wave 路线图与风险

## Wave 拆解

| Wave | 内容 | 验证 | 交付标志 |
|---|---|---|---|
| Wave 1 | Cargo 项目骨架、axum 入口、配置模型（Collection/Field）、最小 schema 校验 | `cargo run` 能起、`:6502` 返回 200 | 入口可运行 |
| Wave 2 | documents 表迁移、repository CRUD、Local API、REST 增删改查 | T01/T02/T05/T07 通过 | 配置驱动的 CRUD 闭环 |
| Wave 3（已完成） | Admin UI（schema 渲染列表+表单）、认证、文档级 access | T03/T04 + 手动完成一次后台创建 | 后台可用 |
| Wave 4（已完成） | Hooks、字段级 access、关系 populate、媒体上传、版本草稿 | T06/T08/T09/T10 通过 + 安全用例清单 | 平台能力齐备 |
| Wave 5（已完成） | 迁移命令、部署到 www、代理+域名、测试与文档收尾 | 全量 `cargo test`、clippy、域名访问 200 | 可交接可回滚 |

## 轮次控制

| 项 | 值 |
|---|---|
| 循环轮次 | 默认 3 轮，安全上限 6 轮 |
| 每轮改动点 | ≤ 3 处 |
| 收敛判定 | 终极功能完成 / 轮次到达 / 连续 2 轮仅 P2 微调 → 结束 |
| 超过上限 | 强制结束，输出未完成清单 |

## 风险清单

| 风险 | 等级 | 缓解 |
|---|---|---|
| 动态 schema + `serde_json::Value` 导致类型安全弱 | 中 | 关键字段声明为 indexed 列；Local API 提供 typed wrapper |
| Admin UI 自动生成工作量大 | 高 | Wave 3 只做列表+基础表单，复杂控件迭代 |
| libsql 并发写能力未知 | 中 | POC 压测；触发撤销条件则切 Postgres（见 `01`） |
| doc_fields 查询性能未知 | 中 | POC 用 1 万条文档测试；不行则切物理表 |
| Hook 事务边界设计错误致不一致 | 中 | 按 `09` 默认方案；实测异常再调整 |
| 字段级 access 泄漏敏感字段 | 高 | 强制在序列化前过滤；T04 必须纳入回归 |
| 端口/域名配置与现有服务冲突 | 低 | 严格按 `13` 分配，先 `lsof` 检查 |
| 用户确认前开发造成返工 | 高 | **当前阶段只规划不开发**（本文档集状态） |

## 未验证项（开发前必须 POC）

| 项 | 验证方法 |
|---|---|
| Field 完整类型清单 | 访问 Payload Fields overview 官方文档核对 |
| REST 响应字段 / where 语法 | 访问 Payload REST API 专题页核对 |
| Hooks 触发顺序 | 访问 Payload Hooks 专题页核对 |
| libsql FTS5 可用性 | 临时库执行 `CREATE VIRTUAL TABLE ... USING fts5` |
| rust-embed + SPA 构建链 | 最小 demo 编译并访问静态资源 |
| ~~Rust 工具链版本~~ | **已确认**：rustc/cargo 1.100.1 → edition 2024、jsonwebtoken 12.0.0 |

## 交付边界

- 本规划输出后，**等待用户确认**才进入 Wave 1。
- 用户可指定"先做 Wave 1-2 看看"或调整优先级；未确认前不创建业务代码。

## 资料来源

- Wave 方法：本地技能 `software-project.md` 第四步、`task-decomposition-and-execution`
- 轮次控制：主 SKILL.md 项目启动模板（默认 3 轮 / 安全上限 6 轮 / 每轮 ≤3 改动点）
- 风险条目：本文档集各章节的反选论证与待确认项汇总
