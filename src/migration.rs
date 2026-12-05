use libsql::{Connection, params};
use serde::Serialize;

use crate::repository::format_epoch;

const V1_UP: &str = "
CREATE TABLE IF NOT EXISTS documents (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    collection  TEXT NOT NULL,
    doc_id      TEXT NOT NULL UNIQUE,
    data        TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL,
    status      TEXT NOT NULL DEFAULT 'published'
);
CREATE INDEX IF NOT EXISTS idx_documents_collection ON documents(collection);
CREATE TABLE IF NOT EXISTS doc_fields (
    doc_id     TEXT NOT NULL,
    field      TEXT NOT NULL,
    value_text TEXT,
    value_num  REAL,
    PRIMARY KEY (doc_id, field)
);
CREATE INDEX IF NOT EXISTS idx_doc_fields_lookup ON doc_fields(field, value_text);
CREATE INDEX IF NOT EXISTS idx_doc_fields_num ON doc_fields(field, value_num);
";

const V1_DOWN: &str = "
DROP TABLE IF EXISTS doc_fields;
DROP TABLE IF EXISTS documents;
";

const V3_UP: &str = "
CREATE TABLE IF NOT EXISTS versions (
    version_id TEXT PRIMARY KEY,
    doc_id     TEXT NOT NULL,
    data       TEXT NOT NULL,
    created_at TEXT NOT NULL,
    created_by TEXT
);
CREATE INDEX IF NOT EXISTS idx_versions_doc ON versions(doc_id);
";

const V3_DOWN: &str = "DROP TABLE IF EXISTS versions;";

/// 有序的版本化迁移。V1 建核心表，V2 加审计列，V3 加版本表。
pub enum Migration {
    V1,
    V2,
    V3,
}

impl Migration {
    pub const ALL: &'static [Self] = &[Self::V1, Self::V2, Self::V3];

    pub fn version(&self) -> &'static str {
        match self {
            Self::V1 => "001",
            Self::V2 => "002",
            Self::V3 => "003",
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::V1 => "initial",
            Self::V2 => "audit_columns",
            Self::V3 => "versions",
        }
    }

    async fn up(&self, conn: &Connection) -> Result<(), String> {
        match self {
            Self::V1 => execute_batch(conn, V1_UP).await,
            Self::V2 => {
                ensure_column(conn, "documents", "created_by").await?;
                ensure_column(conn, "documents", "updated_by").await?;
                Ok(())
            }
            Self::V3 => execute_batch(conn, V3_UP).await,
        }
    }

    async fn down(&self, conn: &Connection) -> Result<(), String> {
        match self {
            Self::V1 => execute_batch(conn, V1_DOWN).await,
            Self::V2 => {
                drop_column_if_exists(conn, "documents", "created_by").await?;
                drop_column_if_exists(conn, "documents", "updated_by").await?;
                Ok(())
            }
            Self::V3 => execute_batch(conn, V3_DOWN).await,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct MigrationStatus {
    pub version: String,
    pub name: String,
    pub applied: bool,
}

/// 迁移管理器：记录已应用版本到 schema_migrations 表。
pub struct MigrationManager<'a> {
    conn: &'a Connection,
}

impl<'a> MigrationManager<'a> {
    pub fn new(conn: &'a Connection) -> Self {
        Self { conn }
    }

    async fn ensure_table(&self) -> Result<(), String> {
        execute_batch(
            self.conn,
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version    TEXT PRIMARY KEY,
                name       TEXT NOT NULL,
                applied_at TEXT NOT NULL
            );",
        )
        .await
    }

    async fn applied_versions(&self) -> Result<Vec<String>, String> {
        self.ensure_table().await?;
        let mut rows = self
            .conn
            .query("SELECT version FROM schema_migrations ORDER BY version", ())
            .await
            .map_err(|error| error.to_string())?;
        let mut versions = Vec::new();
        while let Some(row) = rows.next().await.map_err(|error| error.to_string())? {
            versions.push(row.get::<String>(0).map_err(|error| error.to_string())?);
        }
        Ok(versions)
    }

    pub async fn status(&self) -> Result<Vec<MigrationStatus>, String> {
        let applied = self.applied_versions().await?;
        Ok(Migration::ALL
            .iter()
            .map(|migration| MigrationStatus {
                version: migration.version().to_string(),
                name: migration.name().to_string(),
                applied: applied.iter().any(|version| version == migration.version()),
            })
            .collect())
    }

    /// 按顺序应用所有未执行迁移，返回本次应用的版本号。
    pub async fn up(&self) -> Result<Vec<String>, String> {
        let applied = self.applied_versions().await?;
        let mut done = Vec::new();
        for migration in Migration::ALL {
            if applied.iter().any(|version| version == migration.version()) {
                continue;
            }
            migration.up(self.conn).await?;
            let now = format_epoch(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            );
            self.conn
                .execute(
                    "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                    params![migration.version(), migration.name(), now.as_str()],
                )
                .await
                .map_err(|error| error.to_string())?;
            done.push(migration.version().to_string());
        }
        Ok(done)
    }

    /// 回滚最后一个已应用版本，返回被回滚的版本号。
    pub async fn rollback(&self) -> Result<Option<String>, String> {
        self.ensure_table().await?;
        // 限定作用域，确保读游标在 DDL 前释放，避免 "database table is locked"。
        let version = {
            let mut rows = self
                .conn
                .query(
                    "SELECT version FROM schema_migrations ORDER BY version DESC LIMIT 1",
                    (),
                )
                .await
                .map_err(|error| error.to_string())?;
            let Some(row) = rows.next().await.map_err(|error| error.to_string())? else {
                return Ok(None);
            };
            row.get::<String>(0).map_err(|error| error.to_string())?
        };
        let migration = Migration::ALL
            .iter()
            .find(|migration| migration.version() == version)
            .ok_or_else(|| format!("未知迁移版本: {version}"))?;
        migration.down(self.conn).await?;
        self.conn
            .execute(
                "DELETE FROM schema_migrations WHERE version = ?1",
                params![version.as_str()],
            )
            .await
            .map_err(|error| error.to_string())?;
        Ok(Some(version))
    }
}

async fn execute_batch(conn: &Connection, sql: &str) -> Result<(), String> {
    let _ = conn.execute_batch(sql).await.map_err(|error| error.to_string())?;
    Ok(())
}

/// 表名只接受内部常量，避免把用户输入拼进 PRAGMA。
async fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool, String> {
    if !matches!(table, "documents") {
        return Err(format!("不支持检查表: {table}"));
    }
    let mut rows = conn
        .query(&format!("PRAGMA table_info({table})"), ())
        .await
        .map_err(|error| error.to_string())?;
    while let Some(row) = rows.next().await.map_err(|error| error.to_string())? {
        if row.get::<String>(1).map_err(|error| error.to_string())? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn ensure_column(conn: &Connection, table: &str, column: &str) -> Result<(), String> {
    if has_column(conn, table, column).await? {
        return Ok(());
    }
    conn.execute(
        &format!("ALTER TABLE {table} ADD COLUMN {column} TEXT"),
        (),
    )
    .await
    .map_err(|error| error.to_string())?;
    Ok(())
}

async fn drop_column_if_exists(conn: &Connection, table: &str, column: &str) -> Result<(), String> {
    if !has_column(conn, table, column).await? {
        return Ok(());
    }
    conn.execute(&format!("ALTER TABLE {table} DROP COLUMN {column}"), ())
        .await
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use libsql::Builder;

    use super::*;

    async fn memory_conn() -> Connection {
        let db = Builder::new_local(":memory:")
            .build()
            .await
            .expect("build memory db");
        db.connect().expect("connect")
    }

    #[tokio::test]
    async fn up_applies_all_and_is_idempotent() {
        let conn = memory_conn().await;
        let manager = MigrationManager::new(&conn);

        let initial = manager.status().await.expect("status failed");
        assert_eq!(initial.len(), 3);
        assert!(initial.iter().all(|item| !item.applied));

        assert_eq!(manager.up().await.expect("up failed"), ["001", "002", "003"]);
        assert!(manager.up().await.expect("second up failed").is_empty());
        assert!(manager.status().await.expect("status failed").iter().all(|item| item.applied));
    }

    #[tokio::test]
    async fn rollback_reverses_last_version() {
        let conn = memory_conn().await;
        let manager = MigrationManager::new(&conn);
        manager.up().await.expect("up failed");

        assert_eq!(manager.rollback().await.expect("rollback failed").as_deref(), Some("003"));
        let status = manager.status().await.expect("status failed");
        assert!(!status[2].applied);
        assert!(status[0].applied && status[1].applied);

        assert_eq!(manager.up().await.expect("re-up failed"), ["003"]);
    }
}
