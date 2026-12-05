use axum::http::StatusCode;
use serde_json::json;

use crate::{
    access::{AccessRule, Principal},
    config::{Collection, Config, Field, FieldType},
    repository::Document,
};

#[test]
fn pagination_clamps_invalid_values() {
    assert_eq!(super::pagination_params(Some(0), None), (1, 1));
    assert_eq!(super::pagination_params(Some(1000), Some(0)), (100, 1));
    assert_eq!(super::pagination_params(None, None), (10, 1));
}

#[test]
fn page_start_saturates_on_overflow() {
    assert_eq!(super::page_start(1, 10), 0);
    assert_eq!(super::page_start(2, 10), 10);
    assert_eq!(super::page_start(usize::MAX, 10), usize::MAX);
}

#[test]
fn required_validation_rejects_missing_and_null() {
    let config = Config::new().collection(
        Collection::new("posts")
            .field(Field::new("title", FieldType::Text).required())
            .field(Field::new("body", FieldType::Textarea)),
    );

    assert!(super::validate_required(&config, "posts", &json!({"title": "ok"})).is_ok());
    assert!(super::validate_required(&config, "posts", &json!({})).is_err());
    assert!(super::validate_required(&config, "posts", &json!({"title": null})).is_err());
    assert!(super::validate_required(&config, "posts", &json!({"title": ""})).is_ok());
}

#[test]
fn private_fields_are_not_serialized() {
    let config = Config::new().collection(
        Collection::new("users")
            .field(Field::new("email", FieldType::Text))
            .field(Field::new("password_hash", FieldType::Text).private()),
    );
    let doc = Document {
        doc_id: "u1".to_string(),
        collection: "users".to_string(),
        data: json!({"email": "a@b.c", "password_hash": "secret"}),
        created_at: "2026-01-01T00:00:00Z".to_string(),
        updated_at: "2026-01-01T00:00:00Z".to_string(),
        status: "published".to_string(),
        created_by: None,
        updated_by: None,
    };

    let value = super::document_to_json(&doc, &config, &Principal::default());
    assert_eq!(value["email"], "a@b.c");
    assert!(value.get("password_hash").is_none());
    assert_eq!(value["id"], "u1");
}

#[test]
fn access_checks_distinguish_unauthorized_and_forbidden() {
    let anon = Principal::default();
    let user = Principal {
        user_id: Some("u1".to_string()),
        roles: vec![],
    };

    assert_eq!(
        super::require_access(&AccessRule::Authenticated, &anon, None)
            .unwrap_err()
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert!(super::require_access(&AccessRule::Authenticated, &user, None).is_ok());

    let owner_doc = Document {
        doc_id: "d1".to_string(),
        collection: "posts".to_string(),
        data: json!({}),
        created_at: String::new(),
        updated_at: String::new(),
        status: "published".to_string(),
        created_by: Some("u2".to_string()),
        updated_by: None,
    };
    assert_eq!(
        super::require_access(&AccessRule::Owner, &user, Some(&owner_doc))
            .unwrap_err()
            .0,
        StatusCode::FORBIDDEN
    );
}

#[test]
fn merge_patch_preserves_unsubmitted_and_private_fields() {
    let existing = json!({"title": "old", "password_hash": "secret", "views": 3});
    let merged = super::merge_patch(&existing, &json!({"title": "new"}));

    assert_eq!(merged["title"], "new");
    assert_eq!(merged["password_hash"], "secret");
    assert_eq!(merged["views"], 3);
}

#[tokio::test]
async fn unique_field_rejects_duplicate_and_allows_self() {
    use std::sync::Arc;

    use crate::{auth::AuthConfig, repository::Repository};

    let config = Config::new().collection(
        Collection::new("users")
            .field(Field::new("email", FieldType::Text).required().unique())
            .field(Field::new("password_hash", FieldType::Text).required().private()),
    );
    let state = super::AppState {
        repo: Arc::new(Repository::open(":memory:").await.unwrap()),
        config: Arc::new(config.clone()),
        auth: Arc::new(AuthConfig::development()),
        login_attempts: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        write_lock: Arc::new(tokio::sync::Mutex::new(())),
        login_max_failures: 0,
        login_lock_seconds: 0,
    };

    let first = json!({"email": "a@b.c", "password_hash": "h1"});
    assert!(super::validate_unique(&state, "users", &first, None).await.is_ok());
    state.repo.create("users", first).await.unwrap();

    let duplicate = json!({"email": "a@b.c", "password_hash": "h2"});
    assert!(super::validate_unique(&state, "users", &duplicate, None).await.is_err());

    let own_id = state.repo.list("users").await.unwrap()[0].doc_id.clone();
    assert!(super::validate_unique(&state, "users", &duplicate, Some(&own_id)).await.is_ok());
}

#[tokio::test]
async fn relation_population_respects_depth() {
    use std::sync::Arc;

    use crate::{auth::AuthConfig, repository::Repository};

    // 三层关系链：a -> b -> c
    let config = Config::new()
        .collection(
            Collection::new("chain")
                .field(Field::new("name", FieldType::Text))
                .field(Field::new("next", FieldType::Relationship).relation("chain")),
        );
    let state = super::AppState {
        repo: Arc::new(Repository::open(":memory:").await.unwrap()),
        config: Arc::new(config),
        auth: Arc::new(AuthConfig::development()),
        login_attempts: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        write_lock: Arc::new(tokio::sync::Mutex::new(())),
        login_max_failures: 0,
        login_lock_seconds: 0,
    };
    let principal = Principal::default();

    let c = state.repo.create("chain", json!({"name": "c"})).await.unwrap();
    let b = state
        .repo
        .create("chain", json!({"name": "b", "next": c.doc_id.clone()}))
        .await
        .unwrap();
    let a = state
        .repo
        .create("chain", json!({"name": "a", "next": b.doc_id.clone()}))
        .await
        .unwrap();
    let mut json = super::document_to_json(&a, &state.config, &principal);

    // depth=1：a.next 是 b 的对象，但 b.next 仍是 id
    super::populate_relations(&mut json, "chain", &state, &principal, 1).await;
    assert_eq!(json["next"]["name"], "b");
    assert_eq!(json["next"]["next"], b.data["next"]);

    // depth=2：b.next 展开为 c 的对象
    let mut json2 = super::document_to_json(&a, &state.config, &principal);
    super::populate_relations(&mut json2, "chain", &state, &principal, 2).await;
    assert_eq!(json2["next"]["name"], "b");
    assert_eq!(json2["next"]["next"]["name"], "c");
}

#[tokio::test]
async fn relation_population_handles_cycles() {
    use std::sync::Arc;

    use crate::{auth::AuthConfig, repository::Repository};

    let config = Config::new().collection(
        Collection::new("chain")
            .field(Field::new("name", FieldType::Text))
            .field(Field::new("next", FieldType::Relationship).relation("chain")),
    );
    let state = super::AppState {
        repo: Arc::new(Repository::open(":memory:").await.unwrap()),
        config: Arc::new(config),
        auth: Arc::new(AuthConfig::development()),
        login_attempts: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        write_lock: Arc::new(tokio::sync::Mutex::new(())),
        login_max_failures: 0,
        login_lock_seconds: 0,
    };
    let principal = Principal::default();

    // a <-> b 循环引用
    let a = state.repo.create("chain", json!({"name": "a"})).await.unwrap();
    let b = state
        .repo
        .create("chain", json!({"name": "b", "next": a.doc_id.clone()}))
        .await
        .unwrap();
    state
        .repo
        .update(&a.doc_id, json!({"name": "a", "next": b.doc_id.clone()}))
        .await
        .unwrap();

    let mut json = super::document_to_json(
        &state.repo.find_by_id(&a.doc_id).await.unwrap().unwrap(),
        &state.config,
        &principal,
    );
    // depth=10 遇到循环应在有限层内停止，不会无限递归
    super::populate_relations(&mut json, "chain", &state, &principal, 10).await;
    assert_eq!(json["next"]["name"], "b");
    // b.next 回到 a 时因 visited 已包含 a，保持为 id
    assert!(json["next"]["next"].is_string());
}

#[tokio::test]
async fn session_revoked_when_removed_or_user_deleted() {
    use std::sync::Arc;

    use crate::{auth::AuthConfig, repository::Repository};

    let config = Config::new().collection(
        Collection::new("users")
            .auth()
            .field(Field::new("email", FieldType::Text))
            .field(Field::new("roles", FieldType::Json))
            .field(Field::new("sessions", FieldType::Json)),
    );
    let auth = AuthConfig::development();
    let state = super::AppState {
        repo: Arc::new(Repository::open(":memory:").await.unwrap()),
        config: Arc::new(config),
        auth: Arc::new(auth.clone()),
        login_attempts: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        write_lock: Arc::new(tokio::sync::Mutex::new(())),
        login_max_failures: 0,
        login_lock_seconds: 0,
    };
    let sid = "session-1";
    let expires = super::chrono_now_secs() + 3600;
    let user = state
        .repo
        .create(
            "users",
            json!({
                "email": "u@t.com",
                "roles": ["admin"],
                "sessions": {sid: expires}
            }),
        )
        .await
        .unwrap();
    let token = crate::auth::issue_token(&user.doc_id, sid, &auth).unwrap();
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        axum::http::header::AUTHORIZATION,
        axum::http::HeaderValue::from_str(&format!("Bearer {token}")).unwrap(),
    );

    // 正常：session 有效，角色为 admin
    let principal = super::principal_from_headers(&state, &headers).await;
    assert!(principal.has_role("admin"));

    // 角色改为 editor → 立即生效（不信任 token 里的角色）
    state
        .repo
        .update(
            &user.doc_id,
            json!({
                "email": "u@t.com",
                "roles": ["editor"],
                "sessions": {sid: expires}
            }),
        )
        .await
        .unwrap();
    let principal = super::principal_from_headers(&state, &headers).await;
    assert!(principal.has_role("editor"));
    assert!(!principal.has_role("admin"), "角色应从数据库实时读取");

    // 删除 session → 令牌失效
    state
        .repo
        .update(
            &user.doc_id,
            json!({"email": "u@t.com", "roles": ["editor"], "sessions": {}}),
        )
        .await
        .unwrap();
    let principal = super::principal_from_headers(&state, &headers).await;
    assert!(!principal.is_authenticated(), "session 删除后令牌应失效");
}

#[tokio::test]
async fn concurrent_unique_creation_is_serialized() {
    use std::sync::Arc;

    use crate::{auth::AuthConfig, repository::Repository};

    let config = Config::new().collection(
        Collection::new("users")
            .auth()
            .field(Field::new("email", FieldType::Text).required().unique()),
    );
    let state = Arc::new(super::AppState {
        repo: Arc::new(Repository::open(":memory:").await.unwrap()),
        config: Arc::new(config),
        auth: Arc::new(AuthConfig::development()),
        login_attempts: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        write_lock: Arc::new(tokio::sync::Mutex::new(())),
        login_max_failures: 0,
        login_lock_seconds: 0,
    });

    // 模拟两个并发请求：串行化后第二个必须看到第一个的写入
    let mut handles = Vec::new();
    for _ in 0..2 {
        let state = state.clone();
        handles.push(tokio::spawn(async move {
            let _guard = state.write_lock.lock().await;
            let data = json!({"email": "dup@t.com"});
            let result = super::validate_unique(&state, "users", &data, None).await;
            if result.is_ok() {
                state.repo.create("users", data).await.unwrap();
                true
            } else {
                false
            }
        }));
    }
    let mut results = Vec::new();
    for handle in handles {
        results.push(handle.await.unwrap());
    }
    assert_eq!(results.iter().filter(|&&ok| ok).count(), 1, "只允许一个成功");
}

#[tokio::test]
async fn numeric_field_uniqueness_works() {
    use std::sync::Arc;

    use crate::{auth::AuthConfig, repository::Repository};

    let config = Config::new().collection(
        Collection::new("codes")
            .field(Field::new("code", FieldType::Number).required().unique()),
    );
    let state = super::AppState {
        repo: Arc::new(Repository::open(":memory:").await.unwrap()),
        config: Arc::new(config),
        auth: Arc::new(AuthConfig::development()),
        login_attempts: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        write_lock: Arc::new(tokio::sync::Mutex::new(())),
        login_max_failures: 0,
        login_lock_seconds: 0,
    };
    let first = json!({"code": 42});
    assert!(super::validate_unique(&state, "codes", &first, None).await.is_ok());
    state.repo.create("codes", first).await.unwrap();
    let duplicate = json!({"code": 42});
    assert!(super::validate_unique(&state, "codes", &duplicate, None).await.is_err());
}

#[tokio::test]
async fn login_rate_limit_locks_after_failures() {
    use std::sync::Arc;

    use crate::{auth::AuthConfig, repository::Repository};

    let state = super::AppState {
        repo: Arc::new(Repository::open(":memory:").await.unwrap()),
        config: Arc::new(Config::new()),
        auth: Arc::new(AuthConfig::development()),
        login_attempts: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
        write_lock: Arc::new(tokio::sync::Mutex::new(())),
        login_max_failures: 0,
        login_lock_seconds: 0,
    };
    for _ in 0..super::DEFAULT_LOGIN_MAX_FAILURES {
        super::record_login_failure(&state, "attacker@example.com");
    }
    assert!(super::login_lock_remaining(&state, "attacker@example.com") > 0);
    assert_eq!(super::login_lock_remaining(&state, "other@example.com"), 0);
    super::clear_login_failures(&state, "attacker@example.com");
    assert_eq!(super::login_lock_remaining(&state, "attacker@example.com"), 0);
}

#[test]
fn magic_bytes_validation() {
    // 合法签名
    assert!(super::verify_magic_bytes(&[0xFF, 0xD8, 0xFF, 0xE0], "image/jpeg").is_ok());
    assert!(super::verify_magic_bytes(
        &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0],
        "image/png"
    )
    .is_ok());
    assert!(super::verify_magic_bytes(b"GIF89a...", "image/gif").is_ok());
    let mut webp = b"RIFF".to_vec();
    webp.extend_from_slice(&[0, 0, 0, 0]);
    webp.extend_from_slice(b"WEBP");
    webp.extend_from_slice(&[0, 0]);
    assert!(super::verify_magic_bytes(&webp, "image/webp").is_ok());

    // 伪装：声明图片但实际是文本
    assert!(super::verify_magic_bytes(b"not an image", "image/jpeg").is_err());
    assert!(super::verify_magic_bytes(b"GIF89a", "image/png").is_err());

    // 未知类型跳过校验
    assert!(super::verify_magic_bytes(b"anything", "text/plain").is_ok());
    assert!(super::verify_magic_bytes(b"anything", "application/pdf").is_ok());
}
