use std::sync::atomic::Ordering;

use serde_json::json;

use super::{DbConfig, Repository};

fn temp_db_path(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("cratel_{}_{}.db", tag, ulid::Ulid::generate()))
}

fn cleanup_db_files(path: &std::path::Path) {
    for suffix in ["", "-wal", "-shm"] {
        let mut name = path.as_os_str().to_os_string();
        name.push(suffix);
        let _ = std::fs::remove_file(std::path::PathBuf::from(name));
    }
}

#[tokio::test]
async fn version_draft_and_publish_roundtrip() {
    let repo = Repository::open(":memory:").await.expect("open failed");
    let doc = repo
        .create("posts", json!({"title": "v1"}))
        .await
        .expect("create failed");

    let version = repo
        .create_version(&doc.doc_id, json!({"title": "v2"}), Some("u1"))
        .await
        .expect("create_version failed");
    assert_eq!(version.data["title"], "v2");
    assert_eq!(version.created_by.as_deref(), Some("u1"));

    let current = repo
        .find_by_id(&doc.doc_id)
        .await
        .expect("find failed")
        .expect("doc missing");
    assert_eq!(current.data["title"], "v1");

    let versions = repo.list_versions(&doc.doc_id).await.expect("list failed");
    assert_eq!(versions.len(), 1);

    let published = repo
        .publish_version(&doc.doc_id, &version.version_id, Some("admin"))
        .await
        .expect("publish failed")
        .expect("version missing");
    assert_eq!(published.data["title"], "v2");
    assert_eq!(published.status, "published");
    assert_eq!(published.updated_by.as_deref(), Some("admin"));

    let indexed = repo
        .find_by_field("posts", "title", "v2")
        .await
        .expect("index lookup failed");
    assert_eq!(indexed.len(), 1);
}

#[tokio::test]
async fn crud_roundtrip() {
    let repo = Repository::open(":memory:").await.expect("open failed");

    let created = repo
        .create("posts", json!({"title": "hello", "views": 42, "published": true}))
        .await
        .expect("create failed");
    assert_eq!(created.collection, "posts");
    assert_eq!(created.status, "published");
    assert!(!created.doc_id.is_empty());
    assert_eq!(created.data["title"], "hello");

    let found = repo
        .find_by_id(&created.doc_id)
        .await
        .expect("find failed")
        .expect("document not found");
    assert_eq!(found.doc_id, created.doc_id);

    let listed = repo.list("posts").await.expect("list failed");
    assert_eq!(listed.len(), 1);

    let updated = repo
        .update(&created.doc_id, json!({"title": "updated", "views": 43}))
        .await
        .expect("update failed")
        .expect("document not found on update");
    assert_eq!(updated.data["title"], "updated");
    assert_eq!(updated.created_at, created.created_at);

    let by_field = repo
        .find_by_field("posts", "title", "updated")
        .await
        .expect("find_by_field failed");
    assert_eq!(by_field.len(), 1);
    assert_eq!(by_field[0].doc_id, created.doc_id);

    let deleted = repo.delete(&created.doc_id).await.expect("delete failed");
    assert!(deleted);
    assert!(repo.find_by_id(&created.doc_id).await.unwrap().is_none());
}

#[tokio::test]
async fn list_globals_returns_all_globals() {
    let repo = Repository::open(":memory:").await.unwrap();
    repo.upsert_global("site-settings", json!({"title": "Site"}), None)
        .await
        .unwrap();
    repo.upsert_global("footer", json!({"text": "Footer"}), None)
        .await
        .unwrap();

    let globals = repo.list_globals().await.unwrap();
    assert_eq!(globals.len(), 2);
    assert_eq!(globals["site-settings"]["title"], "Site");
    assert_eq!(globals["footer"]["text"], "Footer");
}

#[tokio::test]
async fn versions_are_capped() {
    let repo = Repository::open(":memory:").await.unwrap();
    let doc = repo.create("posts", json!({"title": "v0"})).await.unwrap();

    // 创建超过上限的版本
    for i in 0..(super::MAX_VERSIONS_PER_DOC + 3) {
        repo.create_version(&doc.doc_id, json!({"title": format!("v{i}")}), None)
            .await
            .unwrap();
    }

    let versions = repo.list_versions(&doc.doc_id).await.unwrap();
    assert_eq!(versions.len(), super::MAX_VERSIONS_PER_DOC);
    // 最新在前：第一个是最后创建的
    assert_eq!(versions[0].data["title"], format!("v{}", super::MAX_VERSIONS_PER_DOC + 2));
    // 最旧的已被裁剪
    assert_ne!(versions.last().unwrap().data["title"], "v0");
}

#[tokio::test]
async fn create_rejects_non_object() {
    let repo = Repository::open(":memory:").await.unwrap();
    let err = repo.create("posts", json!([1, 2, 3])).await.unwrap_err();
    assert!(err.contains("必须是 JSON 对象"));
}

#[tokio::test]
async fn update_missing_returns_none() {
    let repo = Repository::open(":memory:").await.unwrap();
    let result = repo.update("nonexistent", json!({"title": "x"})).await.unwrap();
    assert!(result.is_none());
}

#[tokio::test]
async fn delete_missing_returns_false() {
    let repo = Repository::open(":memory:").await.unwrap();
    assert!(!repo.delete("nonexistent").await.unwrap());
}

#[tokio::test]
async fn lists_are_collection_scoped() {
    let repo = Repository::open(":memory:").await.unwrap();
    repo.create("posts", json!({"title": "a"})).await.unwrap();
    repo.create("posts", json!({"title": "b"})).await.unwrap();
    repo.create("pages", json!({"title": "c"})).await.unwrap();

    assert_eq!(repo.list("posts").await.unwrap().len(), 2);
    assert_eq!(repo.list("pages").await.unwrap().len(), 1);
    assert_eq!(repo.list("empty").await.unwrap().len(), 0);
}

#[tokio::test]
async fn epoch_format_matches_z_suffix() {
    let s = super::format_epoch_for_test(0);
    assert_eq!(s, "1970-01-01T00:00:00Z");
    let s = super::format_epoch_for_test(1_760_000_000);
    assert!(s.ends_with('Z'));
    assert_eq!(s.len(), 20);
}

#[tokio::test]
async fn query_paginates_and_counts() {
    let repo = Repository::open(":memory:").await.unwrap();
    for i in 0..5 {
        repo.create("posts", json!({"title": format!("post-{i}"), "views": i}))
            .await
            .unwrap();
    }

    let (page1, total) = repo.query("posts", &[], None, None, 2, 0).await.unwrap();
    assert_eq!(total, 5);
    assert_eq!(page1.len(), 2);

    let (page2, total) = repo.query("posts", &[], None, None, 2, 2).await.unwrap();
    assert_eq!(total, 5);
    assert_eq!(page2.len(), 2);
    assert_ne!(page1[0].doc_id, page2[0].doc_id);

    let (page3, _) = repo.query("posts", &[], None, None, 2, 4).await.unwrap();
    assert_eq!(page3.len(), 1);
}

#[tokio::test]
async fn query_filters_by_field() {
    let repo = Repository::open(":memory:").await.unwrap();
    repo.create("posts", json!({"title": "alpha", "status": "public"}))
        .await
        .unwrap();
    repo.create("posts", json!({"title": "beta", "status": "private"}))
        .await
        .unwrap();

    let filters = vec![("status".to_string(), "public".to_string())];
    let (docs, total) = repo.query("posts", &filters, None, None, 10, 0).await.unwrap();
    assert_eq!(total, 1);
    assert_eq!(docs[0].data["title"], "alpha");

    let numeric = vec![("views".to_string(), "42".to_string())];
    repo.create("posts", json!({"title": "gamma", "views": 42}))
        .await
        .unwrap();
    let (docs, total) = repo.query("posts", &numeric, None, None, 10, 0).await.unwrap();
    assert_eq!(total, 1);
    assert_eq!(docs[0].data["title"], "gamma");
}

#[tokio::test]
async fn query_sorts_by_field() {
    let repo = Repository::open(":memory:").await.unwrap();
    repo.create("posts", json!({"title": "b", "views": 2}))
        .await
        .unwrap();
    repo.create("posts", json!({"title": "a", "views": 1}))
        .await
        .unwrap();
    repo.create("posts", json!({"title": "c", "views": 3}))
        .await
        .unwrap();

    let (asc, _) = repo.query("posts", &[], None, Some("views"), 10, 0).await.unwrap();
    assert_eq!(asc[0].data["title"], "a");
    assert_eq!(asc[2].data["title"], "c");

    let (desc, _) = repo.query("posts", &[], None, Some("-views"), 10, 0).await.unwrap();
    assert_eq!(desc[0].data["title"], "c");
    assert_eq!(desc[2].data["title"], "a");
}

#[tokio::test]
async fn query_sorts_text_fields_lexicographically() {
    let repo = Repository::open(":memory:").await.unwrap();
    // 纯中文/字母文本 CAST 成 REAL 都会变 0，必须按 value_text 字典序排。
    repo.create("posts", json!({"title": "香蕉"})).await.unwrap();
    repo.create("posts", json!({"title": "苹果"})).await.unwrap();
    repo.create("posts", json!({"title": "橙子"})).await.unwrap();

    let (asc, _) = repo.query("posts", &[], None, Some("title"), 10, 0).await.unwrap();
    let titles: Vec<&str> = asc.iter().map(|d| d.data["title"].as_str().unwrap()).collect();
    let mut expected = titles.clone();
    expected.sort();
    assert_eq!(titles, expected, "文本字段应按字典序排序，而非 CAST 成数字");
}

#[tokio::test]
async fn query_filters_by_owner() {
    let repo = Repository::open(":memory:").await.unwrap();
    repo.create_with_actor("posts", json!({"title": "mine"}), Some("u1"))
        .await
        .unwrap();
    repo.create_with_actor("posts", json!({"title": "theirs"}), Some("u2"))
        .await
        .unwrap();

    let (docs, total) = repo.query("posts", &[], Some("u1"), None, 10, 0).await.unwrap();
    assert_eq!(total, 1);
    assert_eq!(docs[0].data["title"], "mine");

    let (_, total) = repo.query("posts", &[], None, None, 10, 0).await.unwrap();
    assert_eq!(total, 2);
}

#[tokio::test]
async fn pragma_tuning_applies_wal_on_file_db() {
    let path = temp_db_path("wal");
    let repo = Repository::open(path.to_str().unwrap())
        .await
        .expect("open failed");

    let mut rows = repo
        .conn
        .query("PRAGMA journal_mode", ())
        .await
        .expect("pragma query failed");
    let row = rows.next().await.unwrap().unwrap();
    let mode: String = row.get(0).unwrap();
    assert_eq!(mode, "wal", "默认调优应把文件库切到 WAL 模式");

    drop(repo);
    cleanup_db_files(&path);
}

#[tokio::test]
async fn pragma_tuning_can_be_disabled() {
    let path = temp_db_path("no-pragma");
    let config = DbConfig {
        read_conns: 0,
        pragma_tuning: false,
        ..DbConfig::default()
    };
    let repo = Repository::open_with_config(path.to_str().unwrap(), &config)
        .await
        .expect("open failed");

    let mut rows = repo
        .conn
        .query("PRAGMA journal_mode", ())
        .await
        .expect("pragma query failed");
    let row = rows.next().await.unwrap().unwrap();
    let mode: String = row.get(0).unwrap();
    assert_ne!(mode, "wal", "关闭调优时不应启用 WAL");

    drop(repo);
    cleanup_db_files(&path);
}

#[tokio::test]
async fn read_pool_round_robin_and_sees_writes() {
    let path = temp_db_path("pool");
    let config = DbConfig {
        read_conns: 3,
        ..DbConfig::default()
    };
    let repo = Repository::open_with_config(path.to_str().unwrap(), &config)
        .await
        .expect("open failed");
    assert_eq!(repo.read_conns.len(), 3);

    let created = repo
        .create("posts", json!({"title": "pooled"}))
        .await
        .expect("create failed");

    // 多次读取会轮询所有读连接，每次都应看到写连接刚提交的数据。
    for _ in 0..6 {
        let found = repo
            .find_by_id(&created.doc_id)
            .await
            .unwrap()
            .expect("读连接应看到写连接提交的数据");
        assert_eq!(found.data["title"], "pooled");
    }
    assert!(repo.next_read.load(Ordering::Relaxed) >= 6);

    drop(repo);
    cleanup_db_files(&path);
}

#[tokio::test]
async fn memory_db_forces_single_connection() {
    let config = DbConfig {
        read_conns: 4,
        ..DbConfig::default()
    };
    let repo = Repository::open_with_config(":memory:", &config)
        .await
        .expect("open failed");
    // libsql 内存库每条连接是独立数据库，必须强制单连接，否则读写互相不可见。
    assert!(repo.read_conns.is_empty());
    let created = repo.create("posts", json!({"title": "mem"})).await.unwrap();
    assert_eq!(
        repo.find_by_id(&created.doc_id).await.unwrap().unwrap().data["title"],
        "mem"
    );
}
