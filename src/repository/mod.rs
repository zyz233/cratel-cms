use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use libsql::{Builder, Connection, params, params_from_iter, Value as SqlValue};
use serde_json::Value;

use crate::migration::MigrationManager;

/// 每个文档保留的最大草稿版本数，超出后删除最旧的。
/// 用 rowid 判断插入顺序（ULID 在同一毫秒内不保证字典序）。
const MAX_VERSIONS_PER_DOC: usize = 50;

#[cfg(test)]
mod tests;

/// 为文档 JSON 中的标量字段生成批量 INSERT 参数，把逐字段写入合并成一条 SQL。
/// 返回 (SQL, 参数列表)；没有可索引字段时 SQL 为空。
fn build_field_index_insert(doc_id: &str, data: &Value) -> (String, Vec<SqlValue>) {
    let mut rows: Vec<(String, Option<String>, Option<f64>)> = Vec::new();
    if let Some(obj) = data.as_object() {
        for (field, value) in obj {
            let (text, num) = match value {
                Value::String(s) => (Some(s.clone()), None),
                Value::Number(n) => (None, n.as_f64()),
                Value::Bool(b) => (Some(b.to_string()), None),
                _ => (None, None),
            };
            if text.is_some() || num.is_some() {
                rows.push((field.clone(), text, num));
            }
        }
    }
    if rows.is_empty() {
        return (String::new(), Vec::new());
    }
    let mut values = Vec::with_capacity(rows.len() * 4);
    let mut placeholders = Vec::with_capacity(rows.len());
    let mut index = 1;
    for (field, text, num) in rows {
        placeholders.push(format!(
            "(?{index}, ?{}, ?{}, ?{})",
            index + 1,
            index + 2,
            index + 3
        ));
        values.push(SqlValue::Text(doc_id.to_string()));
        values.push(SqlValue::Text(field));
        values.push(text.map(SqlValue::Text).unwrap_or(SqlValue::Null));
        values.push(num.map(SqlValue::Real).unwrap_or(SqlValue::Null));
        index += 4;
    }
    let sql = format!(
        "INSERT INTO doc_fields (doc_id, field, value_text, value_num) VALUES {}",
        placeholders.join(", ")
    );
    (sql, values)
}

/// 文档记录，对应 documents 表的一行。
#[derive(Debug, Clone)]
pub struct Document {
    pub doc_id: String,
    pub collection: String,
    pub data: Value,
    pub created_at: String,
    pub updated_at: String,
    pub status: String,
    pub created_by: Option<String>,
    pub updated_by: Option<String>,
}

impl Document {
    fn from_row(row: &libsql::Row) -> Result<Self, libsql::Error> {
        let data_str: String = row.get(2)?;
        Ok(Self {
            doc_id: row.get(0)?,
            collection: row.get(1)?,
            data: serde_json::from_str(&data_str).unwrap_or(Value::Null),
            created_at: row.get(3)?,
            updated_at: row.get(4)?,
            status: row.get(5)?,
            created_by: row.get(6)?,
            updated_by: row.get(7)?,
        })
    }
}

/// 文档版本记录。
#[derive(Debug, Clone)]
pub struct Version {
    pub version_id: String,
    pub doc_id: String,
    pub data: Value,
    pub created_at: String,
    pub created_by: Option<String>,
}

impl Version {
    fn from_row(row: &libsql::Row) -> Result<Self, libsql::Error> {
        let data_str: String = row.get(2)?;
        Ok(Self {
            version_id: row.get(0)?,
            doc_id: row.get(1)?,
            data: serde_json::from_str(&data_str).unwrap_or(Value::Null),
            created_at: row.get(3)?,
            created_by: row.get(4)?,
        })
    }
}

/// Globals 在 documents 表中使用的保留 collection 名，doc_id 即 global slug。
const GLOBAL_COLLECTION: &str = "_globals";

/// 数据库连接配置。读连接池默认关闭，避免改变既有行为；按需显式开启。
#[derive(Debug, Clone)]
pub struct DbConfig {
    /// 只读连接数量。0 表示不启用连接池，读写共用一条连接。
    pub read_conns: usize,
    /// 是否应用 WAL 与性能优化 PRAGMA。默认开启。
    pub pragma_tuning: bool,
    /// busy_timeout 毫秒数。
    pub busy_timeout_ms: u64,
    /// SQLite 页缓存，负数为 KiB。
    pub cache_size_kib: i64,
}

impl Default for DbConfig {
    fn default() -> Self {
        Self {
            read_conns: 0,
            pragma_tuning: true,
            busy_timeout_ms: 5000,
            cache_size_kib: -64000,
        }
    }
}

/// 存储层：持有 libsql 连接，归属 documents、doc_fields 与 versions 表。
///
/// 写操作与迁移固定走 `conn`；只读操作优先走 `read_conns` 轮询池。
/// 池为空时读操作复用写连接，行为与改造前完全一致。
pub struct Repository {
    conn: Arc<Connection>,
    read_conns: Vec<Connection>,
    next_read: AtomicUsize,
}

impl Repository {
    /// 用默认配置打开数据库（读连接池关闭）。保留此签名以兼容测试与既有调用。
    pub async fn open(path: &str) -> Result<Self, String> {
        Self::open_with_config(path, &DbConfig::default()).await
    }

    /// 用指定配置打开数据库并应用所有未执行迁移。
    ///
    /// 注意：libsql 的 `:memory:` 每次 `connect()` 都是独立的内存库，
    /// 因此内存库强制使用单连接，忽略 `read_conns` 配置。
    pub async fn open_with_config(path: &str, config: &DbConfig) -> Result<Self, String> {
        let db = Builder::new_local(path)
            .build()
            .await
            .map_err(|error| error.to_string())?;
        let conn = db.connect().map_err(|error| error.to_string())?;

        let in_memory = path == ":memory:";
        if config.pragma_tuning && !in_memory {
            Self::apply_pragmas(&conn, config).await?;
        }

        let read_conns = if in_memory || config.read_conns == 0 {
            Vec::new()
        } else {
            let mut pool = Vec::with_capacity(config.read_conns);
            for _ in 0..config.read_conns {
                let read_conn = db.connect().map_err(|error| error.to_string())?;
                if config.pragma_tuning {
                    Self::apply_pragmas(&read_conn, config).await?;
                }
                pool.push(read_conn);
            }
            pool
        };

        let repo = Self {
            conn: Arc::new(conn),
            read_conns,
            next_read: AtomicUsize::new(0),
        };
        repo.init().await?;
        Ok(repo)
    }

    /// 连接级 PRAGMA：`busy_timeout` 用 libsql API，其余走 batch。
    /// `journal_mode=WAL` 是数据库级持久设置，每条连接重复执行是幂等的。
    async fn apply_pragmas(conn: &Connection, config: &DbConfig) -> Result<(), String> {
        conn.busy_timeout(Duration::from_millis(config.busy_timeout_ms))
            .map_err(|error| error.to_string())?;
        let sql = format!(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=NORMAL;
             PRAGMA cache_size={};
             PRAGMA temp_store=MEMORY;",
            config.cache_size_kib
        );
        conn.execute_batch(&sql)
            .await
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    /// 取一条只读连接；池为空时复用写连接。
    fn read_conn(&self) -> &Connection {
        if self.read_conns.is_empty() {
            self.conn.as_ref()
        } else {
            let index = self.next_read.fetch_add(1, Ordering::Relaxed) % self.read_conns.len();
            &self.read_conns[index]
        }
    }

    async fn init(&self) -> Result<(), String> {
        let _ = MigrationManager::new(&self.conn).up().await?;
        Ok(())
    }

    fn now() -> String {
        // 格式 Z，与项目既有约定一致（无需 chrono 依赖）
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        format_epoch(secs)
    }

    /// 创建文档。data 必须是 JSON 对象。
    pub async fn create(&self, collection: &str, data: Value) -> Result<Document, String> {
        self.create_with_actor(collection, data, None).await
    }

    /// 带创建者身份的创建，供访问控制和审计使用。
    pub async fn create_with_actor(
        &self,
        collection: &str,
        data: Value,
        actor: Option<&str>,
    ) -> Result<Document, String> {
        if !data.is_object() {
            return Err("data 必须是 JSON 对象".to_string());
        }

        let doc_id = ulid::Ulid::generate().to_string();
        let now = Self::now();
        let data_str = serde_json::to_string(&data).map_err(|e| e.to_string())?;

        let tx = self.conn.transaction().await.map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO documents (collection, doc_id, data, created_at, updated_at, status, created_by, updated_by)
             VALUES (?1, ?2, ?3, ?4, ?5, 'published', ?6, ?7)",
            params![collection, doc_id.as_str(), data_str.as_str(), now.as_str(), now.as_str(), actor, actor],
        )
        .await
        .map_err(|e| e.to_string())?;

        // 为 JSON 中的标量字段建索引行（批量写入）
        let (sql, values) = build_field_index_insert(&doc_id, &data);
        if !sql.is_empty() {
            tx.execute(&sql, params_from_iter(values))
                .await
                .map_err(|e| e.to_string())?;
        }
        tx.commit().await.map_err(|e| e.to_string())?;

        Ok(Document {
            doc_id,
            collection: collection.to_string(),
            data,
            created_at: now.clone(),
            updated_at: now,
            status: "published".to_string(),
            created_by: actor.map(str::to_string),
            updated_by: actor.map(str::to_string),
        })
    }

    /// 按多个 ID 批量查询文档，避免关系填充时的 N+1 查询。
    pub async fn find_by_ids(&self, ids: &[String]) -> Result<Vec<Document>, String> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let placeholders = (1..=ids.len())
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT doc_id, collection, data, created_at, updated_at, status, created_by, updated_by
             FROM documents WHERE doc_id IN ({placeholders})"
        );
        let values: Vec<SqlValue> = ids.iter().map(|id| SqlValue::Text(id.clone())).collect();
        let mut rows = self
            .read_conn()
            .query(&sql, params_from_iter(values))
            .await
            .map_err(|e| e.to_string())?;
        let mut docs = Vec::new();
        while let Some(row) = rows.next().await.map_err(|e| e.to_string())? {
            docs.push(Document::from_row(&row).map_err(|e| e.to_string())?);
        }
        Ok(docs)
    }

    /// 按 ID 查单条文档。
    pub async fn find_by_id(&self, doc_id: &str) -> Result<Option<Document>, String> {
        let mut rows = self
            .read_conn()
            .query(
                "SELECT doc_id, collection, data, created_at, updated_at, status, created_by, updated_by
                 FROM documents WHERE doc_id = ?1",
                params![doc_id],
            )
            .await
            .map_err(|e| e.to_string())?;
        match rows.next().await.map_err(|e| e.to_string())? {
            Some(row) => Ok(Some(Document::from_row(&row).map_err(|e| e.to_string())?)),
            None => Ok(None),
        }
    }

    /// 列出某集合的全部文档（按创建时间倒序）。分页留到后续 Wave。
    pub async fn list(&self, collection: &str) -> Result<Vec<Document>, String> {
        let mut rows = self
            .read_conn()
            .query(
                "SELECT doc_id, collection, data, created_at, updated_at, status, created_by, updated_by
                 FROM documents WHERE collection = ?1
                 ORDER BY created_at DESC, id DESC",
                params![collection],
            )
            .await
            .map_err(|e| e.to_string())?;
        let mut docs = Vec::new();
        while let Some(row) = rows.next().await.map_err(|e| e.to_string())? {
            docs.push(Document::from_row(&row).map_err(|e| e.to_string())?);
        }
        Ok(docs)
    }

    /// 列出某集合的前 N 条文档（按创建时间倒序），供官网区块按需读取。
    pub async fn list_limited(&self, collection: &str, limit: usize) -> Result<Vec<Document>, String> {
        let mut rows = self
            .read_conn()
            .query(
                "SELECT doc_id, collection, data, created_at, updated_at, status, created_by, updated_by
                 FROM documents WHERE collection = ?1
                 ORDER BY created_at DESC, id DESC LIMIT ?2",
                params![collection, limit as i64],
            )
            .await
            .map_err(|e| e.to_string())?;
        let mut docs = Vec::new();
        while let Some(row) = rows.next().await.map_err(|e| e.to_string())? {
            docs.push(Document::from_row(&row).map_err(|e| e.to_string())?);
        }
        Ok(docs)
    }

    /// SQL 层分页查询：过滤、排序、计数、分页全部下推到数据库。
    ///
    /// `filters` 为字段名到等值条件的列表（走 doc_fields 索引）。
    /// `owner` 为 Owner 规则下的创建者 ID，Some 时只返回该用户创建的文档。
    /// `sort` 为排序字段，前缀 `-` 表示降序；空字段或特殊字段按创建时间倒序。
    /// 返回 (当前页文档, 过滤后总数)。
    pub async fn query(
        &self,
        collection: &str,
        filters: &[(String, String)],
        owner: Option<&str>,
        sort: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> Result<(Vec<Document>, usize), String> {
        let mut where_parts = vec!["d.collection = ?".to_string()];
        let mut values: Vec<SqlValue> = vec![SqlValue::Text(collection.to_string())];

        if let Some(owner) = owner {
            where_parts.push("d.created_by = ?".to_string());
            values.push(SqlValue::Text(owner.to_string()));
        }

        for (field, expected) in filters {
            // 数值既可能存 value_num 也可能存 value_text（布尔），两边都匹配。
            let numeric = expected.parse::<f64>().ok();
            where_parts.push(
                "EXISTS (SELECT 1 FROM doc_fields f WHERE f.doc_id = d.doc_id \
                 AND f.field = ? AND (f.value_text = ? OR f.value_num = ?))"
                    .to_string(),
            );
            values.push(SqlValue::Text(field.clone()));
            values.push(SqlValue::Text(expected.clone()));
            values.push(numeric.map(SqlValue::Real).unwrap_or(SqlValue::Null));
        }

        let where_sql = where_parts.join(" AND ");

        // 计数查询：同样的 WHERE，不含排序分页。
        let count_sql = format!(
            "SELECT COUNT(*) FROM documents d WHERE {where_sql}"
        );
        let mut count_rows = self
            .read_conn()
            .query(&count_sql, params_from_iter(values.iter().cloned()))
            .await
            .map_err(|e| e.to_string())?;
        let total: usize = match count_rows.next().await.map_err(|e| e.to_string())? {
            Some(row) => {
                let n: i64 = row.get(0).map_err(|e| e.to_string())?;
                n.max(0) as usize
            }
            None => 0,
        };

        // 排序：白名单列走 documents 表索引，其余走 doc_fields 子查询。
        let (descending, sort_field) = match sort {
            Some(value) if value.starts_with('-') => (true, &value[1..]),
            Some(value) => (false, value),
            None => (true, "created_at"),
        };
        let direction = if descending { "DESC" } else { "ASC" };
        let order_sql = match sort_field {
            "created_at" | "updated_at" | "status" | "doc_id" => {
                format!("d.{sort_field} {direction}, d.doc_id {direction}")
            }
            "" => "d.created_at DESC, d.doc_id DESC".to_string(),
            field => {
                values.push(SqlValue::Text(field.to_string()));
                let p = values.len();
                // 数值字段按 value_num 排，文本/布尔字段按 value_text 排。
                // 两个表达式总有一个为 NULL：SQLite 中同组 NULL 不影响相对顺序。
                format!(
                    "(SELECT f.value_num FROM doc_fields f \
                        WHERE f.doc_id = d.doc_id AND f.field = ?{p}) {direction}, \
                     (SELECT f.value_text FROM doc_fields f \
                        WHERE f.doc_id = d.doc_id AND f.field = ?{p}) {direction}, \
                     d.created_at DESC, d.doc_id DESC"
                )
            }
        };

        let data_sql = format!(
            "SELECT d.doc_id, d.collection, d.data, d.created_at, d.updated_at, d.status, \
                    d.created_by, d.updated_by \
             FROM documents d WHERE {where_sql} ORDER BY {order_sql} LIMIT ? OFFSET ?"
        );
        values.push(SqlValue::Integer(limit as i64));
        values.push(SqlValue::Integer(offset as i64));

        let mut rows = self
            .read_conn()
            .query(&data_sql, params_from_iter(values.iter().cloned()))
            .await
            .map_err(|e| e.to_string())?;
        let mut docs = Vec::new();
        while let Some(row) = rows.next().await.map_err(|e| e.to_string())? {
            docs.push(Document::from_row(&row).map_err(|e| e.to_string())?);
        }
        Ok((docs, total))
    }

    /// 更新文档（整体替换 data）。返回更新后的文档；不存在返回 None。
    pub async fn update(&self, doc_id: &str, data: Value) -> Result<Option<Document>, String> {
        self.update_with_actor(doc_id, data, None).await
    }

    /// 带操作者身份的更新。
    pub async fn update_with_actor(
        &self,
        doc_id: &str,
        data: Value,
        actor: Option<&str>,
    ) -> Result<Option<Document>, String> {
        if !data.is_object() {
            return Err("data 必须是 JSON 对象".to_string());
        }

        let Some(existing) = self.find_by_id(doc_id).await? else {
            return Ok(None);
        };

        let now = Self::now();
        let data_str = serde_json::to_string(&data).map_err(|e| e.to_string())?;

        let tx = self.conn.transaction().await.map_err(|e| e.to_string())?;
        let affected = tx
            .execute(
                "UPDATE documents SET data = ?1, updated_at = ?2, updated_by = ?3 WHERE doc_id = ?4",
                params![data_str.as_str(), now.as_str(), actor, doc_id],
            )
            .await
            .map_err(|e| e.to_string())?;
        if affected == 0 {
            return Ok(None);
        }
        tx.execute("DELETE FROM doc_fields WHERE doc_id = ?1", params![doc_id])
            .await
            .map_err(|e| e.to_string())?;
        let (sql, values) = build_field_index_insert(doc_id, &data);
        if !sql.is_empty() {
            tx.execute(&sql, params_from_iter(values))
                .await
                .map_err(|e| e.to_string())?;
        }
        tx.commit().await.map_err(|e| e.to_string())?;

        Ok(Some(Document {
            doc_id: doc_id.to_string(),
            collection: existing.collection,
            data,
            created_at: existing.created_at,
            updated_at: now,
            status: existing.status,
            created_by: existing.created_by,
            updated_by: actor.map(str::to_string),
        }))
    }

    /// 删除文档及其索引行。返回是否删除成功。
    pub async fn delete(&self, doc_id: &str) -> Result<bool, String> {
        let tx = self.conn.transaction().await.map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM doc_fields WHERE doc_id = ?1", params![doc_id])
            .await
            .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM versions WHERE doc_id = ?1", params![doc_id])
            .await
            .map_err(|e| e.to_string())?;
        let affected = tx
            .execute("DELETE FROM documents WHERE doc_id = ?1", params![doc_id])
            .await
            .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(affected > 0)
    }

    /// 一次读取所有 Global，返回 slug -> data 的映射，避免逐条查询。
    pub async fn list_globals(&self) -> Result<std::collections::HashMap<String, Value>, String> {
        let mut rows = self
            .read_conn()
            .query(
                "SELECT doc_id, data FROM documents WHERE collection = ?1",
                params![GLOBAL_COLLECTION],
            )
            .await
            .map_err(|e| e.to_string())?;
        let mut result = std::collections::HashMap::new();
        while let Some(row) = rows.next().await.map_err(|e| e.to_string())? {
            let slug: String = row.get(0).map_err(|e| e.to_string())?;
            let data_str: String = row.get(1).map_err(|e| e.to_string())?;
            let data: Value = serde_json::from_str(&data_str).unwrap_or(Value::Null);
            result.insert(slug, data);
        }
        Ok(result)
    }

    /// 读取单例 Global；未初始化时返回 None。
    pub async fn get_global(&self, slug: &str) -> Result<Option<Document>, String> {
        let mut rows = self
            .read_conn()
            .query(
                "SELECT doc_id, collection, data, created_at, updated_at, status, created_by, updated_by
                 FROM documents WHERE collection = ?1 AND doc_id = ?2",
                params![GLOBAL_COLLECTION, slug],
            )
            .await
            .map_err(|e| e.to_string())?;
        match rows.next().await.map_err(|e| e.to_string())? {
            Some(row) => Ok(Some(Document::from_row(&row).map_err(|e| e.to_string())?)),
            None => Ok(None),
        }
    }

    /// 写入单例 Global：存在则更新，不存在则创建。doc_id 直接使用 slug。
    /// Global 数据量小且不参与字段查询，因此不写 doc_fields 索引。
    pub async fn upsert_global(
        &self,
        slug: &str,
        data: Value,
        actor: Option<&str>,
    ) -> Result<Document, String> {
        if !data.is_object() {
            return Err("data 必须是 JSON 对象".to_string());
        }
        if let Some(existing) = self.get_global(slug).await?
            && let Some(updated) = self.update_with_actor(&existing.doc_id, data.clone(), actor).await?
        {
            return Ok(updated);
        }

        let now = Self::now();
        let data_str = serde_json::to_string(&data).map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "INSERT INTO documents (collection, doc_id, data, created_at, updated_at, status, created_by, updated_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'published', ?6, ?7)",
                params![
                    GLOBAL_COLLECTION,
                    slug,
                    data_str.as_str(),
                    now.as_str(),
                    now.as_str(),
                    actor,
                    actor
                ],
            )
            .await
            .map_err(|e| e.to_string())?;
        Ok(Document {
            doc_id: slug.to_string(),
            collection: GLOBAL_COLLECTION.to_string(),
            data,
            created_at: now.clone(),
            updated_at: now,
            status: "published".to_string(),
            created_by: actor.map(str::to_string),
            updated_by: actor.map(str::to_string),
        })
    }

    /// 按字段等值过滤。仅用于已建索引的标量字段。
    pub async fn find_by_field(
        &self,
        collection: &str,
        field: &str,
        value: &str,
    ) -> Result<Vec<Document>, String> {
        let mut rows = self
            .read_conn()
            .query(
                "SELECT d.doc_id, d.collection, d.data, d.created_at, d.updated_at, d.status,
                        d.created_by, d.updated_by
                 FROM documents d
                 JOIN doc_fields f ON f.doc_id = d.doc_id
                 WHERE d.collection = ?1 AND f.field = ?2
                   AND (f.value_text = ?3 OR f.value_num = ?4)
                 ORDER BY d.created_at DESC, d.id DESC",
                params![collection, field, value, value.parse::<f64>().ok()],
            )
            .await
            .map_err(|e| e.to_string())?;
        let mut docs = Vec::new();
        while let Some(row) = rows.next().await.map_err(|e| e.to_string())? {
            docs.push(Document::from_row(&row).map_err(|e| e.to_string())?);
        }
        Ok(docs)
    }

    /// 保存草稿版本，不改动主文档。
    pub async fn create_version(
        &self,
        doc_id: &str,
        data: Value,
        actor: Option<&str>,
    ) -> Result<Version, String> {
        if !data.is_object() {
            return Err("data 必须是 JSON 对象".to_string());
        }
        let version_id = ulid::Ulid::generate().to_string();
        let created_at = Self::now();
        let data_str = serde_json::to_string(&data).map_err(|e| e.to_string())?;
        let tx = self.conn.transaction().await.map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO versions (version_id, doc_id, data, created_at, created_by)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                version_id.as_str(),
                doc_id,
                data_str.as_str(),
                created_at.as_str(),
                actor
            ],
        )
        .await
        .map_err(|e| e.to_string())?;
        // 裁剪：按 rowid 倒序保留最新 N 条（ULID 在同一毫秒内不保证字典序）。
        tx.execute(
            "DELETE FROM versions WHERE doc_id = ?1 AND rowid NOT IN \
             (SELECT rowid FROM versions WHERE doc_id = ?1 \
              ORDER BY rowid DESC LIMIT ?2)",
            params![doc_id, MAX_VERSIONS_PER_DOC as i64],
        )
        .await
        .map_err(|e| e.to_string())?;
        tx.commit().await.map_err(|e| e.to_string())?;
        Ok(Version {
            version_id,
            doc_id: doc_id.to_string(),
            data,
            created_at,
            created_by: actor.map(str::to_string),
        })
    }

    /// 列出指定文档的版本（ULID 倒序，即最新在前），最多返回上限条数。
    pub async fn list_versions(&self, doc_id: &str) -> Result<Vec<Version>, String> {
        let mut rows = self
            .read_conn()
            .query(
                "SELECT version_id, doc_id, data, created_at, created_by
                 FROM versions WHERE doc_id = ?1 ORDER BY rowid DESC LIMIT ?2",
                params![doc_id, MAX_VERSIONS_PER_DOC as i64],
            )
            .await
            .map_err(|e| e.to_string())?;
        let mut versions = Vec::new();
        while let Some(row) = rows.next().await.map_err(|e| e.to_string())? {
            versions.push(Version::from_row(&row).map_err(|e| e.to_string())?);
        }
        Ok(versions)
    }

    /// 读取单个版本。
    pub async fn find_version(
        &self,
        doc_id: &str,
        version_id: &str,
    ) -> Result<Option<Version>, String> {
        let mut rows = self
            .read_conn()
            .query(
                "SELECT version_id, doc_id, data, created_at, created_by
                 FROM versions WHERE doc_id = ?1 AND version_id = ?2",
                params![doc_id, version_id],
            )
            .await
            .map_err(|e| e.to_string())?;
        match rows.next().await.map_err(|e| e.to_string())? {
            Some(row) => Ok(Some(Version::from_row(&row).map_err(|e| e.to_string())?)),
            None => Ok(None),
        }
    }

    /// 将版本发布到主记录并同步索引。
    pub async fn publish_version(
        &self,
        doc_id: &str,
        version_id: &str,
        actor: Option<&str>,
    ) -> Result<Option<Document>, String> {
        let Some(version) = self.find_version(doc_id, version_id).await? else {
            return Ok(None);
        };
        let now = Self::now();
        let data_str = serde_json::to_string(&version.data).map_err(|e| e.to_string())?;
        let tx = self.conn.transaction().await.map_err(|e| e.to_string())?;
        let affected = tx
            .execute(
                "UPDATE documents SET data = ?1, updated_at = ?2, updated_by = ?3, status = 'published' WHERE doc_id = ?4",
                params![data_str.as_str(), now.as_str(), actor, doc_id],
            )
            .await
            .map_err(|e| e.to_string())?;
        if affected == 0 {
            return Ok(None);
        }
        tx.execute("DELETE FROM doc_fields WHERE doc_id = ?1", params![doc_id])
            .await
            .map_err(|e| e.to_string())?;
        let (sql, values) = build_field_index_insert(doc_id, &version.data);
        if !sql.is_empty() {
            tx.execute(&sql, params_from_iter(values))
                .await
                .map_err(|e| e.to_string())?;
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        self.find_by_id(doc_id).await
    }
}

/// 把 Unix 秒转成 YYYY-MM-DDTHH:MM:SSZ（纯标准库，避免 chrono 依赖）。
pub(crate) fn format_epoch(secs: u64) -> String {
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (year, month, day) = civil_from_days(days as i64);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year,
        month,
        day,
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Howard Hinnant 的 civil_from_days 算法，把天数和转成公历日期。
fn civil_from_days(days_since_epoch: i64) -> (i64, i64, i64) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    y += if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

/// 供测试直接校验日期算法（不暴露内部实现给业务层）。
#[cfg(test)]
pub fn format_epoch_for_test(secs: u64) -> String {
    format_epoch(secs)
}
