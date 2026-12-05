use std::{collections::HashSet, sync::Arc};

use axum::{
    Extension, Json,
    body::Body,
    extract::{Multipart, Path, Query, RawQuery},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use image::{GenericImageView, ImageFormat, imageops::FilterType};
use serde::Deserialize;
use tokio::io::AsyncWriteExt;
use serde_json::{Value, json};

use crate::{
    access::{AccessRule, Principal},
    auth::{AuthConfig, hash_password, verify_password, verify_token},
    config::{Collection, Config, Field, FieldType, Global},
    hooks::{HookContext, run_after, run_before},
    repository::{Document, Repository, Version},
};

#[cfg(test)]
mod tests;

type ApiResult<T> = Result<T, (StatusCode, Json<Value>)>;

/// 登录失败记录：key 为邮箱，value 为 (失败次数, 首次失败时间)。
pub type LoginAttempts = Arc<std::sync::Mutex<std::collections::HashMap<String, (u32, std::time::Instant)>>>;

const DEFAULT_LOGIN_MAX_FAILURES: u32 = 5;
const DEFAULT_LOGIN_LOCK_SECONDS: u64 = 900;

#[derive(Clone)]
pub struct AppState {
    pub repo: Arc<Repository>,
    pub config: Arc<Config>,
    pub auth: Arc<AuthConfig>,
    /// 登录失败限流状态，所有项目共用。
    pub login_attempts: LoginAttempts,
    /// 写操作串行化锁：保证唯一性校验与写入在同一临界区，消除 TOCTOU 竞态。
    /// 单进程 SQLite 部署足够；多进程部署仍需数据库唯一约束。
    pub write_lock: Arc<tokio::sync::Mutex<()>>,
    /// 登录限流参数（来自 cms.toml [security]）
    pub login_max_failures: u32,
    pub login_lock_seconds: u64,
}

impl AppState {
    pub fn login_max_failures(&self) -> u32 {
        if self.login_max_failures == 0 { DEFAULT_LOGIN_MAX_FAILURES } else { self.login_max_failures }
    }
    pub fn login_lock_seconds(&self) -> u64 {
        if self.login_lock_seconds == 0 { DEFAULT_LOGIN_LOCK_SECONDS } else { self.login_lock_seconds }
    }
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    pub limit: Option<usize>,
    #[serde(default)]
    pub page: Option<usize>,
    /// 关系字段填充层数；0 表示只返回 doc_id。
    #[serde(default)]
    pub depth: Option<u8>,
    /// 读取指定版本而不是当前文档。
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateQuery {
    /// true 时保存为草稿版本，不改动主文档。
    #[serde(default)]
    pub draft: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize)]
pub struct ChangePasswordRequest {
    /// 改自己的密码时需要校验当前密码；管理员重置他人密码时不需要。
    #[serde(default)]
    pub current_password: Option<String>,
    pub new_password: String,
    /// 不传或传自己表示改自己的密码；传他人必须是 admin。
    #[serde(default)]
    pub user_id: Option<String>,
}

/// GET /api/:collection — 列表，支持 limit/page，按文档级 read 规则过滤。
pub async fn list(
    Extension(state): Extension<AppState>,
    Path(collection): Path<String>,
    RawQuery(raw): RawQuery,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let def = collection_def(&state, &collection)?;
    let principal = principal_from_headers(&state, &headers).await;
    require_auth_admin(def, &principal)?;
    require_collection_access(&def.access.read, &principal)?;

    let ListParams {
        limit: limit_param,
        page: page_param,
        depth,
        filters,
        sort,
        search,
    } = parse_list_query(raw.as_deref().unwrap_or(""));
    let (limit, page) = pagination_params(limit_param, page_param);
    let start = page_start(page, limit);

    // Owner 规则且非 admin 时，只读取当前用户创建的文档（下推到 SQL）。
    let owner_filter = match (&def.access.read, principal.has_role("admin")) {
        (AccessRule::Owner, false) => principal.user_id.as_deref(),
        _ => None,
    };

    // 搜索需要递归遍历 JSON，无法下推到 SQL；仅在搜索时走全表路径。
    // 其余情况全部在数据库层完成过滤、排序、计数与分页。
    let (visible, total) = if search.is_some() {
        let all = state.repo.list(&collection).await.map_err(internal_error)?;
        let mut filtered: Vec<Document> = all
            .into_iter()
            .filter(|doc| principal.is_allowed(&def.access.read, doc.created_by.as_deref()))
            .filter(|doc| matches_search(&doc.data, search.as_deref(), def))
            .filter(|doc| {
                filters
                    .iter()
                    .all(|(field, value)| matches_filter(&doc.data, field, value))
            })
            .collect();
        if let Some(sort) = &sort {
            let (field, descending) = match sort.strip_prefix('-') {
                Some(field) => (field, true),
                None => (sort.as_str(), false),
            };
            filtered.sort_by(|left, right| {
                let left_value = left.data.get(field).cloned().unwrap_or(Value::Null);
                let right_value = right.data.get(field).cloned().unwrap_or(Value::Null);
                let ordering = compare_values(&left_value, &right_value);
                if descending { ordering.reverse() } else { ordering }
            });
        }
        let total = filtered.len();
        (filtered.into_iter().skip(start).take(limit).collect::<Vec<_>>(), total)
    } else {
        state
            .repo
            .query(
                &collection,
                &filters,
                owner_filter,
                sort.as_deref(),
                limit,
                start,
            )
            .await
            .map_err(internal_error)?
    };

    let mut docs: Vec<(Value, String)> = visible
        .into_iter()
        .map(|doc| (document_to_json(&doc, &state.config, &principal), collection.clone()))
        .collect();
    if depth > 0 {
        let mut visited = std::collections::HashSet::new();
        for (json, _) in &docs {
            if let Some(id) = json.get("id").and_then(Value::as_str) {
                visited.insert(id.to_string());
            }
        }
        populate_relations_batch(&mut docs, &state, &principal, depth, &mut visited).await;
    }
    let docs: Vec<Value> = docs.into_iter().map(|(json, _)| json).collect();
    let total_pages = total.div_ceil(limit);

    Ok(Json(json!({
        "docs": docs,
        "totalDocs": total,
        "limit": limit,
        "page": page,
        "totalPages": total_pages,
        "hasNextPage": page < total_pages,
    })))
}

/// GET /api/:collection/:id — 单条。
pub async fn get_one(
    Extension(state): Extension<AppState>,
    Path((collection, id)): Path<(String, String)>,
    Query(query): Query<ListQuery>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let def = collection_def(&state, &collection)?;
    let principal = principal_from_headers(&state, &headers).await;
    require_auth_admin(def, &principal)?;
    let doc = find_in_collection(&state, &collection, &id).await?;
    require_access(&def.access.read, &principal, Some(&doc))?;
    if let Some(version_id) = &query.version {
        let version = state
            .repo
            .find_version(&id, version_id)
            .await
            .map_err(internal_error)?
            .ok_or_else(|| not_found("版本不存在"))?;
        return Ok(Json(version_to_json(&version, &state.config, &collection, &principal)));
    }
    let mut json = document_to_json(&doc, &state.config, &principal);
    let depth = query.depth.unwrap_or(0);
    if depth > 0 {
        populate_relations(&mut json, &collection, &state, &principal, depth).await;
    }
    Ok(Json(json))
}

fn client_ip(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(String::from)
        .or_else(|| {
            headers
                .get("x-real-ip")
                .and_then(|value| value.to_str().ok())
                .map(String::from)
        })
}

/// 把管理后台表单里的 password 字段转成 password_hash。
/// 只允许 admin 通过通用创建/更新写密码；普通用户改自己密码走 /api/auth/change-password。
fn take_password_field(
    def: &Collection,
    data: &mut Value,
    principal: &Principal,
) -> ApiResult<bool> {
    if !def.auth {
        return Ok(false);
    }
    let Some(object) = data.as_object_mut() else {
        return Ok(false);
    };
    let Some(raw) = object.remove("password") else {
        return Ok(false);
    };
    if raw.is_null() {
        return Ok(false);
    }
    let Some(password) = raw.as_str() else {
        return Err(bad_request("password 必须是字符串"));
    };
    if password.is_empty() {
        return Ok(false);
    }
    if !principal.has_role("admin") {
        return Err(forbidden("只有管理员可以直接设置用户密码"));
    }
    if password.len() < 8 {
        return Err(bad_request("密码至少 8 个字符"));
    }
    if password.len() > 128 {
        return Err(bad_request("密码不能超过 128 个字符"));
    }
    let hash = hash_password(password).map_err(internal_error)?;
    object.insert("password_hash".to_string(), json!(hash));
    Ok(true)
}
/// POST /api/:collection — 创建。
pub async fn create(
    Extension(state): Extension<AppState>,
    Path(collection): Path<String>,
    headers: HeaderMap,
    Json(data): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let def = collection_def(&state, &collection)?;
    let principal = principal_from_headers(&state, &headers).await;
    require_auth_admin(def, &principal)?;
    require_collection_access(&def.access.create, &principal)?;

    let mut data = data;
    if !data.is_object() {
        return Err(bad_request("请求体必须是 JSON 对象"));
    }
    if collection == "messages"
        && let Some(ip) = client_ip(&headers)
    {
        data["ip"] = json!(ip);
    }
    take_password_field(def, &mut data, &principal)?;
    validate_write_access(def, &principal, &data)?;
    let mut context = HookContext {
        collection: collection.clone(),
        operation: "create",
        actor: principal.user_id.clone(),
        doc_id: None,
    };
    run_before(&def.hooks.before_validate, &context, &mut data)
        .map_err(|error| bad_request(&error))?;
    validate_required(&state.config, &collection, &data)?;
    // 唯一性校验与写入在同一临界区，消除并发 TOCTOU
    let _write_guard = state.write_lock.lock().await;
    validate_unique(&state, &collection, &data, None).await?;
    run_before(&def.hooks.before_change, &context, &mut data)
        .map_err(|error| bad_request(&error))?;

    let mut doc = state
        .repo
        .create_with_actor(&collection, data, principal.user_id.as_deref())
        .await
        .map_err(internal_error)?;
    context.doc_id = Some(doc.doc_id.clone());
    run_after(&def.hooks.after_change, &context, &mut doc.data);
    drop(_write_guard);
    if collection == "messages" {
        let notify_state = state.clone();
        let notify_data = doc.data.clone();
        tokio::spawn(async move {
            crate::notify::maybe_send(notify_state, notify_data).await;
        });
    }
    Ok((
        StatusCode::CREATED,
        Json(document_to_json(&doc, &state.config, &principal)),
    ))
}

/// PATCH /api/:collection/:id — 部分更新（合并到现有 data）。
pub async fn update(
    Extension(state): Extension<AppState>,
    Path((collection, id)): Path<(String, String)>,
    Query(query): Query<UpdateQuery>,
    headers: HeaderMap,
    Json(mut data): Json<Value>,
) -> ApiResult<Json<Value>> {
    let def = collection_def(&state, &collection)?;
    let principal = principal_from_headers(&state, &headers).await;
    if !data.is_object() {
        return Err(bad_request("请求体必须是 JSON 对象"));
    }

    require_auth_admin(def, &principal)?;
    let existing = find_in_collection(&state, &collection, &id).await?;
    require_access(&def.access.update, &principal, Some(&existing))?;

    let password_changed = take_password_field(def, &mut data, &principal)?;
    if password_changed && query.draft.unwrap_or(false) {
        return Err(bad_request("草稿不能修改密码"));
    }
    validate_write_access(def, &principal, &data)?;
    let mut merged = merge_patch(&existing.data, &data);
    let context = HookContext {
        collection: collection.clone(),
        operation: "update",
        actor: principal.user_id.clone(),
        doc_id: Some(id.clone()),
    };
    if password_changed {
        let mut sessions = merged
            .get("sessions")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        sessions.clear();
        if principal.user_id.as_deref() == Some(id.as_str())
            && let Some(token) = extract_token(&headers)
            && let Ok(claims) = verify_token(token, &state.auth)
        {
            sessions.insert(
                claims.sid,
                json!(chrono_now_secs() + state.auth.token_ttl as i64),
            );
        }
        merged["sessions"] = Value::Object(sessions);
    }
    run_before(&def.hooks.before_validate, &context, &mut merged)
        .map_err(|error| bad_request(&error))?;
    validate_required(&state.config, &collection, &merged)?;
    // 唯一性校验与写入在同一临界区，消除并发 TOCTOU
    let _write_guard = state.write_lock.lock().await;
    validate_unique(&state, &collection, &merged, Some(&id)).await?;
    run_before(&def.hooks.before_change, &context, &mut merged)
        .map_err(|error| bad_request(&error))?;

    if query.draft.unwrap_or(false) {
        let version = state
            .repo
            .create_version(&id, merged, principal.user_id.as_deref())
            .await
            .map_err(internal_error)?;
        return Ok(Json(version_to_json(&version, &state.config, &collection, &principal)));
    }

    let mut doc = state
        .repo
        .update_with_actor(&id, merged, principal.user_id.as_deref())
        .await
        .map_err(internal_error)?
        .ok_or_else(|| not_found("文档不存在"))?;
    drop(_write_guard);
    run_after(&def.hooks.after_change, &context, &mut doc.data);
    Ok(Json(document_to_json(&doc, &state.config, &principal)))
}

/// DELETE /api/:collection/:id — 删除。
pub async fn delete(
    Extension(state): Extension<AppState>,
    Path((collection, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> ApiResult<StatusCode> {
    let def = collection_def(&state, &collection)?;
    let principal = principal_from_headers(&state, &headers).await;
    require_auth_admin(def, &principal)?;
    let existing = find_in_collection(&state, &collection, &id).await?;
    require_access(&def.access.delete, &principal, Some(&existing))?;

    let context = HookContext {
        collection: collection.clone(),
        operation: "delete",
        actor: principal.user_id.clone(),
        doc_id: Some(existing.doc_id.clone()),
    };
    let mut data = existing.data.clone();
    run_before(&def.hooks.before_delete, &context, &mut data)
        .map_err(|error| bad_request(&error))?;

    let deleted = state
        .repo
        .delete(&existing.doc_id)
        .await
        .map_err(internal_error)?;
    if deleted {
        // 清理上传文件：原文件 + 生成的变体
        if let Some(upload) = &def.upload {
            let directory = std::path::Path::new(&upload.storage);
            if let Some(path) = existing.data.get("path").and_then(Value::as_str) {
                let _ = tokio::fs::remove_file(directory.join(path)).await;
                for variant in ["thumbnail", "medium"] {
                    let _ = tokio::fs::remove_file(
                        directory.join(format!("{}_{variant}.jpg", existing.doc_id)),
                    )
                    .await;
                }
            }
        }
        run_after(&def.hooks.after_delete, &context, &mut data);
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(not_found("文档不存在"))
    }
}

/// 检查邮箱是否因登录失败过多被锁定；返回剩余锁定秒数。
fn login_lock_remaining(state: &AppState, email: &str) -> u64 {
    let Ok(map) = state.login_attempts.lock() else { return 0 };
    let Some((failures, first)) = map.get(email) else { return 0 };
    if *failures < state.login_max_failures() {
        return 0;
    }
    let elapsed = first.elapsed().as_secs();
    let lock = state.login_lock_seconds();
    if elapsed >= lock {
        0
    } else {
        lock.saturating_sub(elapsed)
    }
}

/// 记录一次登录失败；超过阈值后开始锁定窗口。
fn record_login_failure(state: &AppState, email: &str) {
    let Ok(mut map) = state.login_attempts.lock() else { return };
    let now = std::time::Instant::now();
    let entry = map.entry(email.to_string()).or_insert((0, now));
    if entry.1.elapsed().as_secs() >= state.login_lock_seconds() {
        *entry = (0, now);
    }
    entry.0 += 1;
}

/// 登录成功后清除失败记录。
fn clear_login_failures(state: &AppState, email: &str) {
    if let Ok(mut map) = state.login_attempts.lock() {
        map.remove(email);
    }
}

/// POST /api/auth/login — 通过 auth 集合的 email + password_hash 登录。
pub async fn login(
    Extension(state): Extension<AppState>,
    Json(input): Json<LoginRequest>,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let remaining = login_lock_remaining(&state, &input.email);
    if remaining > 0 {
        return Err(too_many_requests(&format!("登录失败过多，请 {remaining} 秒后重试")));
    }
    let users_slug = state
        .config
        .collections
        .iter()
        .find(|c| c.auth)
        .map(|c| c.slug.clone())
        .ok_or_else(|| internal_error("未配置 auth 集合".to_string()))?;

    let users = state
        .repo
        .find_by_field(&users_slug, "email", &input.email)
        .await
        .map_err(internal_error)?;
    let user = match users.first() {
        Some(user) => user,
        None => {
            record_login_failure(&state, &input.email);
            return Err(unauthorized("邮箱或密码错误"));
        }
    };

    let hash = user
        .data
        .get("password_hash")
        .and_then(Value::as_str)
        .ok_or_else(|| internal_error("用户缺少 password_hash".to_string()))?;
    if !verify_password(&input.password, hash) {
        record_login_failure(&state, &input.email);
        return Err(unauthorized("邮箱或密码错误"));
    }
    clear_login_failures(&state, &input.email);

    // 创建 session：写入用户文档的 sessions 映射（session_id -> 过期时间戳）
    let session_id = crate::auth::new_session_id();
    let mut updated = user.data.clone();
    let mut sessions = updated
        .get("sessions")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    // 清理已过期会话，避免无限增长
    let now = chrono_now_secs();
    sessions.retain(|_, value| value.as_u64().is_some_and(|expires| expires as i64 > now));
    let expires_at = now + state.auth.token_ttl as i64;
    sessions.insert(session_id.clone(), json!(expires_at));
    updated["sessions"] = Value::Object(sessions);
    state
        .repo
        .update_with_actor(&user.doc_id, updated, Some(&user.doc_id))
        .await
        .map_err(internal_error)?;

    let token = crate::auth::issue_token(&user.doc_id, &session_id, &state.auth)
        .map_err(internal_error)?;
    let max_age = state.auth.token_ttl;
    let cookie = format!(
        "cms_session={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age}{}",
        if cfg!(debug_assertions) { "" } else { "; Secure" }
    );
    let mut response = (
        StatusCode::OK,
        Json(json!({
            "token": token,
            "tokenType": "Bearer",
            "user": document_to_json(user, &state.config, &Principal::default()),
        })),
    ).into_response();
    let _ = response.headers_mut().append(
        axum::http::header::SET_COOKIE,
        axum::http::HeaderValue::from_str(&cookie)
            .unwrap_or_else(|_| axum::http::HeaderValue::from_static("")),
    );
    Ok(response)
}

/// GET /api/auth/me — 当前登录用户。
pub async fn me(
    Extension(state): Extension<AppState>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let principal = principal_from_headers(&state, &headers).await;
    let user_id = principal
        .user_id
        .clone()
        .ok_or_else(|| unauthorized("需要登录"))?;
    let users_slug = state
        .config
        .collections
        .iter()
        .find(|collection| collection.auth)
        .map(|collection| collection.slug.as_str())
        .ok_or_else(|| internal_error("未配置 auth 集合".to_string()))?;
    let user = state
        .repo
        .find_by_id(&user_id)
        .await
        .map_err(internal_error)?
        .ok_or_else(|| unauthorized("用户不存在"))?;
    if user.collection != users_slug {
        return Err(unauthorized("用户不存在"));
    }
    Ok(Json(document_to_json(&user, &state.config, &principal)))
}

/// POST /api/auth/change-password — 登录用户改自己的密码，admin 可改任意用户。
pub async fn change_password(
    Extension(state): Extension<AppState>,
    headers: HeaderMap,
    Json(input): Json<ChangePasswordRequest>,
) -> ApiResult<Json<Value>> {
    let principal = principal_from_headers(&state, &headers).await;
    let me = principal
        .user_id
        .clone()
        .ok_or_else(|| unauthorized("需要登录"))?;
    let target = input.user_id.clone().unwrap_or_else(|| me.clone());
    let is_self = target == me;
    if !is_self && !principal.has_role("admin") {
        return Err(forbidden("只有管理员可以修改其他用户的密码"));
    }
    if input.new_password.len() < 8 {
        return Err(bad_request("新密码至少 8 个字符"));
    }
    if input.new_password.len() > 128 {
        return Err(bad_request("新密码不能超过 128 个字符"));
    }

    let users_slug = state
        .config
        .collections
        .iter()
        .find(|collection| collection.auth)
        .map(|collection| collection.slug.clone())
        .ok_or_else(|| internal_error("未配置 auth 集合".to_string()))?;
    let user = state
        .repo
        .find_by_id(&target)
        .await
        .map_err(internal_error)?
        .filter(|user| user.collection == users_slug)
        .ok_or_else(|| not_found("用户不存在"))?;

    if is_self {
        let current = input
            .current_password
            .as_deref()
            .ok_or_else(|| bad_request("请输入当前密码"))?;
        let hash = user
            .data
            .get("password_hash")
            .and_then(Value::as_str)
            .ok_or_else(|| internal_error("用户缺少 password_hash".to_string()))?;
        if !verify_password(current, hash) {
            return Err(bad_request("当前密码错误"));
        }
    }

    let new_hash = hash_password(&input.new_password).map_err(internal_error)?;
    let mut updated = user.data.clone();
    updated["password_hash"] = json!(new_hash);

    // 改密后让旧会话失效；改自己时保留当前会话，避免刚改完就被踢下线。
    let mut sessions = updated
        .get("sessions")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    sessions.clear();
    if is_self
        && let Some(token) = extract_token(&headers)
        && let Ok(claims) = verify_token(token, &state.auth)
    {
        sessions.insert(
            claims.sid,
            json!(chrono_now_secs() + state.auth.token_ttl as i64),
        );
    }
    updated["sessions"] = Value::Object(sessions);
    state
        .repo
        .update_with_actor(&target, updated, Some(&me))
        .await
        .map_err(internal_error)?;

    Ok(Json(json!({"ok": true})))
}
/// POST /api/auth/logout — 删除当前 session 并清除 cookie。
pub async fn logout(
    Extension(state): Extension<AppState>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let principal = principal_from_headers(&state, &headers).await;
    if let (Some(user_id), Some(token)) = (principal.user_id.as_deref(), extract_token(&headers)) {
        if let Ok(claims) = verify_token(token, &state.auth) {
            if let Ok(Some(user)) = state.repo.find_by_id(user_id).await {
                let mut updated = user.data.clone();
                if let Some(sessions) = updated.get_mut("sessions").and_then(Value::as_object_mut) {
                    sessions.remove(&claims.sid);
                }
                let _ = state.repo.update_with_actor(user_id, updated, Some(user_id)).await;
            }
        }
    }
    let cookie = "cms_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0";
    let mut response = StatusCode::NO_CONTENT.into_response();
    response.headers_mut().insert(
        axum::http::header::SET_COOKIE,
        axum::http::HeaderValue::from_static(cookie),
    );
    Ok(response)
}

/// 同步生成图片变体的字节数据（CPU 密集），在 spawn_blocking 中调用。
fn encode_image_variants(
    bytes: Vec<u8>,
    mime: String,
) -> Vec<(String, Vec<u8>, u32, u32)> {
    if !matches!(mime.as_str(), "image/jpeg" | "image/png" | "image/webp") {
        return Vec::new();
    }
    let Ok(source) = image::load_from_memory(&bytes) else {
        return Vec::new();
    };
    let mut variants = Vec::new();
    for (name, max_width) in [("thumbnail", 320u32), ("medium", 800u32)] {
        let resized = source.resize(max_width, max_width * 2, FilterType::Lanczos3);
        let (width, height) = resized.dimensions();
        let mut buffer = std::io::Cursor::new(Vec::new());
        if resized.write_to(&mut buffer, ImageFormat::Jpeg).is_err() {
            continue;
        }
        variants.push((name.to_string(), buffer.into_inner(), width, height));
    }
    variants
}

/// 为图片生成 thumbnail/medium 变体并写入磁盘，CPU 密集部分在阻塞线程池执行。
async fn build_image_variants(
    bytes: &[u8],
    mime: &str,
    directory: &std::path::Path,
    doc_id: &str,
) -> Value {
    let bytes_owned = bytes.to_vec();
    let mime_owned = mime.to_string();
    let variants = match tokio::task::spawn_blocking(move || {
        encode_image_variants(bytes_owned, mime_owned)
    })
    .await
    {
        Ok(variants) => variants,
        Err(error) => {
            eprintln!("[upload] 图片变体生成失败: {error}");
            return json!({});
        }
    };

    let mut sizes = serde_json::Map::new();
    for (name, data, width, height) in variants {
        let name_on_disk = format!("{doc_id}_{name}.jpg");
        if tokio::fs::write(directory.join(&name_on_disk), data)
            .await
            .is_err()
        {
            continue;
        }
        let url = format!("/media/{doc_id}?size={name}");
        sizes.insert(
            name,
            json!({
                "url": url,
                "width": width,
                "height": height,
            }),
        );
    }
    Value::Object(sizes)
}

/// 校验文件内容与声明的 MIME 类型是否匹配（防止伪装 Content-Type）。
/// 只校验有明确文件头特征的图片格式，其他类型跳过内容检查。
fn verify_magic_bytes(bytes: &[u8], mime: &str) -> Result<(), String> {
    let matches = |signature: &[u8]| bytes.len() >= signature.len() && bytes.starts_with(signature);
    let valid = match mime {
        "image/jpeg" => matches(&[0xFF, 0xD8, 0xFF]),
        "image/png" => matches(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
        "image/gif" => matches(b"GIF8"),
        "image/webp" => {
            bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP"
        }
        _ => return Ok(()),
    };
    if valid {
        Ok(())
    } else {
        Err(format!("文件内容与声明的类型不匹配: {mime}"))
    }
}

pub async fn upload(
    Extension(state): Extension<AppState>,
    Path(collection): Path<String>,
    headers: HeaderMap,
    multipart: Multipart,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let def = collection_def(&state, &collection)?;
    let config = def
        .upload
        .as_ref()
        .ok_or_else(|| not_found("集合未启用上传"))?;
    let principal = principal_from_headers(&state, &headers).await;
    require_collection_access(&def.access.create, &principal)?;

    let mut multipart = multipart;
    let mut file_data: Option<(String, String, Vec<u8>)> = None;
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| bad_request("multipart 解析失败"))?
    {
        if field.name() == Some("file") {
            let filename = field.file_name().unwrap_or("upload.bin").to_string();
            let content_type = field
                .content_type()
                .unwrap_or("application/octet-stream")
                .to_string();
            let bytes = field
                .bytes()
                .await
                .map_err(|_| bad_request("读取文件内容失败"))?;
            file_data = Some((filename, content_type, bytes.to_vec()));
            break;
        }
    }
    let (filename, content_type, bytes) = file_data.ok_or_else(|| bad_request("缺少 file 字段"))?;

    if !config
        .mime_types
        .iter()
        .any(|allowed| content_type.starts_with(allowed))
    {
        return Err(bad_request(&format!("不允许的文件类型: {}", content_type)));
    }
    if bytes.len() > config.max_size {
        return Err(bad_request("文件超过大小限制"));
    }
    if let Err(error) = verify_magic_bytes(&bytes, &content_type) {
        return Err(bad_request(&error));
    }

    let safe_name = filename
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("upload.bin")
        .replace("..", "_");
    let safe_name = if safe_name.is_empty() {
        "upload.bin".to_string()
    } else {
        safe_name
    };
    let doc_id = ulid::Ulid::generate().to_string();
    let stored_name = format!("{}_{}", doc_id, safe_name);
    let directory = std::path::Path::new(&config.storage);
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(|error| internal_error(error.to_string()))?;
    let path = directory.join(&stored_name);
    let temp_path = path.with_extension("uploading");

    let mut file = tokio::fs::File::create(&temp_path)
        .await
        .map_err(|error| internal_error(error.to_string()))?;
    file.write_all(&bytes)
        .await
        .map_err(|error| internal_error(error.to_string()))?;
    file.flush()
        .await
        .map_err(|error| internal_error(error.to_string()))?;
    drop(file);
    if let Err(error) = tokio::fs::rename(&temp_path, &path).await {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(internal_error(error.to_string()));
    }

    let data = json!({
        "filename": safe_name,
        "mime_type": content_type,
        "size": bytes.len(),
        "url": "",
        "path": stored_name,
        "sizes": {},
    });
    let doc = match state
        .repo
        .create_with_actor(&collection, data, principal.user_id.as_deref())
        .await
    {
        Ok(doc) => doc,
        Err(error) => {
            let _ = tokio::fs::remove_file(&path).await;
            return Err(internal_error(error));
        }
    };

    // repository 会生成最终 doc_id，变体文件名与 URL 必须以它为基准。
    let sizes = build_image_variants(&bytes, &content_type, directory, &doc.doc_id).await;
    let mut updated = doc.data.clone();
    updated["url"] = json!(format!("/media/{}", doc.doc_id));
    if sizes.as_object().is_some_and(|map| !map.is_empty()) {
        updated["sizes"] = sizes;
    }
    let final_doc = match state
        .repo
        .update_with_actor(&doc.doc_id, updated.clone(), principal.user_id.as_deref())
        .await
    {
        Ok(Some(updated_doc)) => updated_doc,
        Ok(None) => doc,
        Err(error) => {
            // 回滚：删除数据库记录和所有已写文件，避免孤儿文件残留。
            let _ = state.repo.delete(&doc.doc_id).await;
            let _ = tokio::fs::remove_file(&path).await;
            if let Some(map) = updated["sizes"].as_object() {
                for variant in ["thumbnail", "medium"] {
                    if map.contains_key(variant) {
                        let _ = tokio::fs::remove_file(
                            directory.join(format!("{}_{variant}.jpg", doc.doc_id)),
                        )
                        .await;
                    }
                }
            }
            return Err(internal_error(error));
        }
    };
    Ok((
        StatusCode::CREATED,
        Json(document_to_json(&final_doc, &state.config, &principal)),
    ))
}

/// GET /media/:doc_id — 读取已上传文件，走集合 read 权限。
pub async fn media_file(
    Extension(state): Extension<AppState>,
    Path(doc_id): Path<String>,
    Query(query): Query<std::collections::HashMap<String, String>>,
    headers: HeaderMap,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let principal = principal_from_headers(&state, &headers).await;
    let doc = state
        .repo
        .find_by_id(&doc_id)
        .await
        .map_err(internal_error)?
        .ok_or_else(|| not_found("文件不存在"))?;
    let def = collection_def(&state, &doc.collection)?;
    let config = def
        .upload
        .as_ref()
        .ok_or_else(|| not_found("文件不存在"))?;
    require_access(&def.access.read, &principal, Some(&doc))?;

    let stored_name = doc
        .data
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| not_found("文件记录损坏"))?;
    if stored_name.contains('/') || stored_name.contains('\\') || stored_name.contains("..") {
        return Err(bad_request("非法文件路径"));
    }
    let original_mime = doc
        .data
        .get("mime_type")
        .and_then(Value::as_str)
        .unwrap_or("application/octet-stream");
    let size = query.get("size").map(String::as_str).unwrap_or_default();
    let has_variant = matches!(size, "thumbnail" | "medium")
        && doc.data.get("sizes").and_then(|value| value.get(size)).is_some();
    let (file_name, mime) = if has_variant {
        (format!("{}_{}.jpg", doc_id, size), "image/jpeg")
    } else {
        (stored_name.to_string(), original_mime)
    };
    let bytes = tokio::fs::read(std::path::Path::new(&config.storage).join(&file_name))
        .await
        .map_err(|_| not_found("文件不存在"))?;

    Ok(Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
        .body(Body::from(bytes))
        .expect("构造文件响应失败"))
}

/// GET /api/:collection/:id/versions — 列出版本。
pub async fn list_versions(
    Extension(state): Extension<AppState>,
    Path((collection, id)): Path<(String, String)>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let def = collection_def(&state, &collection)?;
    let principal = principal_from_headers(&state, &headers).await;
    let doc = find_in_collection(&state, &collection, &id).await?;
    require_access(&def.access.update, &principal, Some(&doc))?;
    let versions = state.repo.list_versions(&id).await.map_err(internal_error)?;
    Ok(Json(json!({
        "versions": versions
            .iter()
            .map(|version| version_to_json(version, &state.config, &collection, &principal))
            .collect::<Vec<_>>()
    })))
}

/// GET /api/:collection/:id/versions/:version_id — 读取单个版本。
pub async fn get_version(
    Extension(state): Extension<AppState>,
    Path((collection, id, version_id)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let def = collection_def(&state, &collection)?;
    let principal = principal_from_headers(&state, &headers).await;
    let doc = find_in_collection(&state, &collection, &id).await?;
    require_access(&def.access.update, &principal, Some(&doc))?;
    let version = state
        .repo
        .find_version(&id, &version_id)
        .await
        .map_err(internal_error)?
        .ok_or_else(|| not_found("版本不存在"))?;
    Ok(Json(version_to_json(&version, &state.config, &collection, &principal)))
}

/// POST /api/:collection/:id/versions/:version_id/publish — 发布版本到主记录。
pub async fn publish_version(
    Extension(state): Extension<AppState>,
    Path((collection, id, version_id)): Path<(String, String, String)>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let def = collection_def(&state, &collection)?;
    let principal = principal_from_headers(&state, &headers).await;
    let doc = find_in_collection(&state, &collection, &id).await?;
    require_access(&def.access.update, &principal, Some(&doc))?;

    // 发布前复用正常写入的校验链，防止草稿绕过必填/唯一性校验
    let version = state
        .repo
        .find_version(&id, &version_id)
        .await
        .map_err(internal_error)?
        .ok_or_else(|| not_found("版本不存在"))?;
    validate_write_access(def, &principal, &version.data)?;
    validate_required(&state.config, &collection, &version.data)?;
    // 唯一性校验与发布写入在同一临界区
    let _write_guard = state.write_lock.lock().await;
    validate_unique(&state, &collection, &version.data, Some(&id)).await?;

    let mut published = state
        .repo
        .publish_version(&id, &version_id, principal.user_id.as_deref())
        .await
        .map_err(internal_error)?
        .ok_or_else(|| not_found("版本不存在"))?;
    let context = HookContext {
        collection: collection.clone(),
        operation: "publish",
        actor: principal.user_id.clone(),
        doc_id: Some(id.clone()),
    };
    run_after(&def.hooks.after_change, &context, &mut published.data);
    Ok(Json(document_to_json(&published, &state.config, &principal)))
}

fn version_to_json(
    version: &Version,
    config: &Config,
    collection: &str,
    principal: &Principal,
) -> Value {
    let mut value = version.data.clone();
    if let Some(def) = config.collections.iter().find(|item| item.slug == collection) {
        strip_restricted_fields(&mut value, &def.fields, principal, version.created_by.as_deref());
    }
    if let Some(obj) = value.as_object_mut() {
        obj.insert("versionId".to_string(), json!(version.version_id));
        obj.insert("docId".to_string(), json!(version.doc_id));
        obj.insert("createdAt".to_string(), json!(version.created_at));
        if let Some(actor) = &version.created_by {
            obj.insert("createdBy".to_string(), json!(actor));
        }
    }
    value
}

/// GET /api/globals/{slug} — 读取单例 Global，未初始化时返回空对象。
pub async fn get_global(
    Extension(state): Extension<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<Value>> {
    let def = global_def(&state, &slug)?;
    let principal = principal_from_headers(&state, &headers).await;
    if !principal.is_allowed(&def.access.read, None) {
        return Err(global_access_error(&principal));
    }
    let data = state
        .repo
        .get_global(&slug)
        .await
        .map_err(internal_error)?
        .map(|doc| doc.data)
        .unwrap_or_else(|| Value::Object(serde_json::Map::new()));
    // 字段级脱敏：防止 private 字段（如 SMTP 密码）经 Globals API 读回
    let mut data = data;
    strip_restricted_fields(&mut data, &def.fields, &principal, None);
    Ok(Json(data))
}

/// PATCH /api/globals/{slug} — 合并更新单例 Global。
pub async fn update_global(
    Extension(state): Extension<AppState>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Json(data): Json<Value>,
) -> ApiResult<Json<Value>> {
    let def = global_def(&state, &slug)?;
    let principal = principal_from_headers(&state, &headers).await;
    if !principal.is_allowed(&def.access.update, None) {
        return Err(global_access_error(&principal));
    }
    if !data.is_object() {
        return Err(bad_request("请求体必须是 JSON 对象"));
    }
    let existing = state
        .repo
        .get_global(&slug)
        .await
        .map_err(internal_error)?
        .map(|doc| doc.data)
        .unwrap_or_else(|| json!({}));
    let merged = merge_patch(&existing, &data);
    for field in &def.fields {
        if field.required && merged.get(&field.name).is_none_or(|value| value.is_null()) {
            return Err(bad_request(&format!("字段 '{}' 为必填", field.name)));
        }
    }
    let doc = state
        .repo
        .upsert_global(&slug, merged, principal.user_id.as_deref())
        .await
        .map_err(internal_error)?;
    Ok(Json(doc.data))
}

fn collection_def<'a>(state: &'a AppState, slug: &str) -> ApiResult<&'a Collection> {
    state
        .config
        .collections
        .iter()
        .find(|c| c.slug == slug)
        .ok_or_else(|| not_found("collection 不存在"))
}

fn global_def<'a>(state: &'a AppState, slug: &str) -> ApiResult<&'a Global> {
    state
        .config
        .globals
        .iter()
        .find(|item| item.slug == slug)
        .ok_or_else(|| not_found("global 不存在"))
}

fn global_access_error(principal: &Principal) -> (StatusCode, Json<Value>) {
    if principal.is_authenticated() {
        forbidden("无权限访问该全局配置")
    } else {
        unauthorized("需要登录")
    }
}

async fn find_in_collection(
    state: &AppState,
    collection: &str,
    id: &str,
) -> ApiResult<Document> {
    state
        .repo
        .find_by_id(id)
        .await
        .map_err(internal_error)?
        .filter(|d| d.collection == collection)
        .ok_or_else(|| not_found("文档不存在"))
}

/// 从请求头或 cookie 中提取 JWT。
fn extract_token(headers: &HeaderMap) -> Option<&str> {
    if let Some(raw) = headers.get("authorization").and_then(|v| v.to_str().ok())
        && let Some(token) = raw.strip_prefix("Bearer ")
    {
        return Some(token.trim());
    }
    // HTTP-only cookie（Payload 风格）
    if let Some(raw) = headers.get("cookie").and_then(|v| v.to_str().ok()) {
        for pair in raw.split(';') {
            let pair = pair.trim();
            if let Some(value) = pair.strip_prefix("cms_session=") {
                return Some(value);
            }
        }
    }
    None
}

/// 解析 JWT 并验证会话（Payload session 风格）：
/// JWT 只带 sub/sid/exp，角色和权限从数据库实时读取。
async fn principal_from_headers(state: &AppState, headers: &HeaderMap) -> Principal {
    let Some(token) = extract_token(headers) else {
        return Principal::default();
    };
    let claims = match verify_token(token, &state.auth) {
        Ok(claims) => claims,
        Err(_) => return Principal::default(),
    };
    // 回查用户并验证 session 仍然有效
    let Ok(Some(user)) = state.repo.find_by_id(&claims.sub).await else {
        return Principal::default();
    };
    let sessions = user.data.get("sessions");
    let session_valid = sessions
        .and_then(Value::as_object)
        .and_then(|map| map.get(&claims.sid))
        .and_then(Value::as_u64)
        .is_some_and(|expires_at| (expires_at as i64) > chrono_now_secs());
    if !session_valid {
        return Principal::default();
    }
    let roles = user
        .data
        .get("roles")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|| vec!["editor".to_string()]);
    Principal {
        user_id: Some(claims.sub),
        roles,
    }
}

fn chrono_now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// auth 集合的用户管理只允许 admin；登录用户改自己密码走 /api/auth/change-password。
fn require_auth_admin(def: &Collection, principal: &Principal) -> ApiResult<()> {
    if def.auth && !principal.has_role("admin") {
        return Err(forbidden("只有管理员可以管理用户"));
    }
    Ok(())
}
/// 集合级（尚未读取文档）的权限检查。
fn require_collection_access(rule: &AccessRule, principal: &Principal) -> ApiResult<()> {
    if principal.has_role("admin") || matches!(rule, AccessRule::Anyone) {
        return Ok(());
    }
    if !principal.is_authenticated() {
        return Err(unauthorized("需要登录"));
    }
    if let AccessRule::HasRole(roles) = rule
        && !roles.iter().any(|role| principal.has_role(role))
    {
        return Err(forbidden("无权限执行该操作"));
    }
    Ok(())
}

/// 文档级权限检查；owner 规则需要文档创建者信息。
fn require_access(rule: &AccessRule, principal: &Principal, doc: Option<&Document>) -> ApiResult<()> {
    let owner = doc.and_then(|d| d.created_by.as_deref());
    if principal.is_allowed(rule, owner) {
        Ok(())
    } else if principal.is_authenticated() {
        Err(forbidden("无权限执行该操作"))
    } else {
        Err(unauthorized("需要登录"))
    }
}

/// 统一的字段级脱敏：删除 private 字段和 read_access 不允许的字段。
/// document_to_json 和 version_to_json 共用，避免版本端点绕过读权限。
fn strip_restricted_fields(
    value: &mut Value,
    fields: &[Field],
    principal: &Principal,
    owner: Option<&str>,
) {
    let Some(obj) = value.as_object_mut() else { return };
    for field in fields {
        if field.private {
            obj.remove(&field.name);
            continue;
        }
        if let Some(rule) = &field.read_access
            && !principal.is_allowed(rule, owner)
        {
            obj.remove(&field.name);
        }
    }
}

fn document_to_json(doc: &Document, config: &Config, principal: &Principal) -> Value {
    let context = HookContext {
        collection: doc.collection.clone(),
        operation: "read",
        actor: principal.user_id.clone(),
        doc_id: Some(doc.doc_id.clone()),
    };
    let def = config.collections.iter().find(|c| c.slug == doc.collection);
    let mut value = doc.data.clone();

    if let Some(def) = def {
        run_after(&def.hooks.before_read, &context, &mut value);
        strip_restricted_fields(&mut value, &def.fields, principal, doc.created_by.as_deref());
    }
    if let Some(obj) = value.as_object_mut() {
        obj.insert("id".to_string(), json!(doc.doc_id));
        obj.insert("createdAt".to_string(), json!(doc.created_at));
        obj.insert("updatedAt".to_string(), json!(doc.updated_at));
        obj.insert("status".to_string(), json!(doc.status));
    }
    if let Some(def) = def {
        run_after(&def.hooks.after_read, &context, &mut value);
    }
    value
}

/// 收集一个文档中所有 Relationship 字段的关联 id 和期望集合。
fn relation_fields(def: &Collection) -> Vec<(String, String)> {
    def.fields
        .iter()
        .filter(|field| field.field_type == FieldType::Relationship)
        .filter_map(|field| {
            field
                .relation
                .as_ref()
                .map(|slug| (field.name.clone(), slug.clone()))
        })
        .collect()
}

/// 批量填充关系字段：一次查询加载当前层所有关联文档，递归展开到指定深度。
///
/// `docs` 中每个元素是 (JSON, 所属集合 slug)。`visited` 记录已展开的文档 id，防止循环引用。
async fn populate_relations_batch(
    docs: &mut [(Value, String)],
    state: &AppState,
    principal: &Principal,
    depth: u8,
    visited: &mut std::collections::HashSet<String>,
) {
    if depth == 0 || docs.is_empty() {
        return;
    }

    // 第一遍：收集所有要加载的关联 id（去重）
    let mut to_load: Vec<String> = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();
    for (json, collection) in docs.iter() {
        let Some(def) = state.config.collections.iter().find(|c| c.slug == *collection) else {
            continue;
        };
        for (field_name, _) in relation_fields(def) {
            let Some(raw) = json.get(&field_name) else { continue };
            match raw {
                Value::String(id) => {
                    if seen_ids.insert(id.clone()) {
                        to_load.push(id.clone());
                    }
                }
                Value::Array(ids) => {
                    for id in ids.iter().filter_map(Value::as_str) {
                        if seen_ids.insert(id.to_string()) {
                            to_load.push(id.to_string());
                        }
                    }
                }
                _ => {}
            }
        }
    }

    // 一次批量查询（替代 N+1）
    let loaded = state.repo.find_by_ids(&to_load).await.unwrap_or_default();
    let mut by_id: std::collections::HashMap<String, (Value, String)> =
        std::collections::HashMap::new();
    for doc in loaded {
        let Some(def) = state.config.collections.iter().find(|c| c.slug == doc.collection) else {
            continue;
        };
        if !principal.is_allowed(&def.access.read, doc.created_by.as_deref()) {
            continue;
        }
        let json = document_to_json(&doc, &state.config, principal);
        by_id.insert(doc.doc_id.clone(), (json, doc.collection.clone()));
    }

    // 第二遍：填充到各文档，同时收集下一层要递归的文档
    let mut next_level: Vec<(Value, String)> = Vec::new();
    let mut next_visited = std::collections::HashSet::new();
    for (json, collection) in docs.iter_mut() {
        let Some(def) = state.config.collections.iter().find(|c| c.slug == *collection) else {
            continue;
        };
        for (field_name, target_slug) in relation_fields(def) {
            let Some(raw) = json.get(&field_name).cloned() else { continue };
            match raw {
                Value::String(id) => {
                    if let Some((value, actual_slug)) = by_id.get(&id)
                        && actual_slug == &target_slug
                        && !visited.contains(&id)
                    {
                        if let Some(object) = json.as_object_mut() {
                            object.insert(field_name.clone(), value.clone());
                        }
                        if depth > 1 && next_visited.insert(id.clone()) {
                            next_level.push((value.clone(), actual_slug.clone()));
                        }
                    }
                }
                Value::Array(ids) => {
                    let mut populated = Vec::new();
                    for id in ids.iter().filter_map(Value::as_str) {
                        if let Some((value, actual_slug)) = by_id.get(id)
                            && actual_slug == &target_slug
                            && !visited.contains(id)
                        {
                            populated.push(value.clone());
                            if depth > 1 && next_visited.insert(id.to_string()) {
                                next_level.push((value.clone(), actual_slug.clone()));
                            }
                        }
                    }
                    if let Some(object) = json.as_object_mut() {
                        object.insert(field_name.clone(), json!(populated));
                    }
                }
                _ => {}
            }
        }
    }

    if depth > 1 {
        visited.extend(next_visited);
        Box::pin(populate_relations_batch(
            &mut next_level,
            state,
            principal,
            depth - 1,
            visited,
        ))
        .await;

        // 递归填充的是 next_level 中的副本，需回写到父文档的关系字段。
        let finalized: std::collections::HashMap<String, Value> = next_level
            .into_iter()
            .filter_map(|(value, _)| {
                let id = value.get("id").and_then(Value::as_str)?.to_string();
                Some((id, value))
            })
            .collect();
        for (json, collection) in docs.iter_mut() {
            let Some(def) = state.config.collections.iter().find(|c| c.slug == *collection) else {
                continue;
            };
            for (field_name, _) in relation_fields(def) {
                if let Some(object) = json.as_object_mut() {
                    match object.get_mut(&field_name) {
                        Some(Value::Object(map)) => {
                            if let Some(id) = map.get("id").and_then(Value::as_str)
                                && let Some(final_value) = finalized.get(id)
                            {
                                object.insert(field_name.clone(), final_value.clone());
                            }
                        }
                        Some(Value::Array(items)) => {
                            for item in items.iter_mut() {
                                if let Value::Object(map) = item
                                    && let Some(id) = map.get("id").and_then(Value::as_str)
                                    && let Some(final_value) = finalized.get(id)
                                {
                                    *item = final_value.clone();
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

/// 为单个文档填充关系（兼容旧调用点）。
async fn populate_relations(
    json: &mut Value,
    collection: &str,
    state: &AppState,
    principal: &Principal,
    depth: u8,
) {
    let mut docs = vec![(json.clone(), collection.to_string())];
    let mut visited = std::collections::HashSet::new();
    // 根文档本身也加入 visited，防止自引用回环
    if let Some(id) = json.get("id").and_then(Value::as_str) {
        visited.insert(id.to_string());
    }
    populate_relations_batch(&mut docs, state, principal, depth, &mut visited).await;
    if let Some((value, _)) = docs.into_iter().next() {
        *json = value;
    }
}

fn not_found(message: &str) -> (StatusCode, Json<Value>) {
    (StatusCode::NOT_FOUND, Json(json!({"error": "NOT_FOUND", "message": message})))
}

fn bad_request(message: &str) -> (StatusCode, Json<Value>) {
    (StatusCode::BAD_REQUEST, Json(json!({"error": "VALIDATION_ERROR", "message": message})))
}

fn unauthorized(message: &str) -> (StatusCode, Json<Value>) {
    (StatusCode::UNAUTHORIZED, Json(json!({"error": "UNAUTHORIZED", "message": message})))
}

fn forbidden(message: &str) -> (StatusCode, Json<Value>) {
    (StatusCode::FORBIDDEN, Json(json!({"error": "FORBIDDEN", "message": message})))
}

fn too_many_requests(message: &str) -> (StatusCode, Json<Value>) {
    (
        StatusCode::TOO_MANY_REQUESTS,
        Json(json!({"error": "TOO_MANY_REQUESTS", "message": message})),
    )
}

fn internal_error(message: String) -> (StatusCode, Json<Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({"error": "INTERNAL", "message": message})),
    )
}

struct ListParams {
    limit: Option<usize>,
    page: Option<usize>,
    depth: u8,
    filters: Vec<(String, String)>,
    sort: Option<String>,
    search: Option<String>,
}

/// 解析列表查询串：q 为全文模糊搜索，其余保留参数之外的字段作为等值 where 条件。
fn parse_list_query(raw: &str) -> ListParams {
    let pairs: Vec<(String, String)> = serde_urlencoded::from_str(raw).unwrap_or_default();
    let mut limit = None;
    let mut page = None;
    let mut depth = 0;
    let mut sort = None;
    let mut search = None;
    let mut filters = Vec::new();
    for (key, value) in pairs {
        match key.as_str() {
            "limit" => limit = value.parse().ok(),
            "page" => page = value.parse().ok(),
            "depth" => depth = value.parse().unwrap_or(0),
            "sort" => sort = Some(value),
            "q" => search = Some(value),
            "version" => {}
            _ => filters.push((key, value)),
        }
    }
    ListParams {
        limit,
        page,
        depth,
        filters,
        sort,
        search,
    }
}

/// 递归检查 JSON 是否包含关键词（大小写不敏感），覆盖数组与嵌套对象。
fn value_contains(value: &Value, needle: &str) -> bool {
    match value {
        Value::String(text) => text.to_lowercase().contains(needle),
        Value::Number(number) => number.to_string().contains(needle),
        Value::Bool(flag) => flag.to_string().contains(needle),
        Value::Array(items) => items.iter().any(|item| value_contains(item, needle)),
        Value::Object(map) => map.values().any(|item| value_contains(item, needle)),
        Value::Null => false,
    }
}

/// q 全文搜索：跳过 private 字段，避免私有数据参与匹配。
fn matches_search(data: &Value, query: Option<&str>, def: &Collection) -> bool {
    let Some(query) = query else {
        return true;
    };
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    let private_fields: HashSet<&str> = def
        .fields
        .iter()
        .filter(|field| field.private)
        .map(|field| field.name.as_str())
        .collect();
    data.as_object().is_some_and(|object| {
        object.iter().any(|(name, value)| {
            !private_fields.contains(name.as_str()) && value_contains(value, &needle)
        })
    })
}

fn matches_filter(data: &Value, field: &str, expected: &str) -> bool {
    match data.get(field) {
        Some(Value::String(value)) => value == expected,
        Some(Value::Number(value)) => value.to_string() == expected,
        Some(Value::Bool(value)) => value.to_string() == expected,
        _ => false,
    }
}

fn compare_values(left: &Value, right: &Value) -> std::cmp::Ordering {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => left
            .as_f64()
            .unwrap_or_default()
            .total_cmp(&right.as_f64().unwrap_or_default()),
        (Value::String(left), Value::String(right)) => left.cmp(right),
        (Value::Bool(left), Value::Bool(right)) => left.cmp(right),
        _ => left.to_string().cmp(&right.to_string()),
    }
}

/// limit 至少为 1，否则 `total.div_ceil(limit)` 会除零 panic。
fn pagination_params(limit: Option<usize>, page: Option<usize>) -> (usize, usize) {
    (limit.unwrap_or(10).clamp(1, 100), page.unwrap_or(1).max(1))
}

/// 饱和乘法，避免超大 page 触发整数溢出 panic。
fn page_start(page: usize, limit: usize) -> usize {
    page.saturating_sub(1).saturating_mul(limit)
}

/// 文档数据必填校验（schema::validate 只校验配置本身）。
fn validate_required(
    config: &Config,
    collection: &str,
    data: &Value,
) -> Result<(), (StatusCode, Json<Value>)> {
    if let Some(def) = config.collections.iter().find(|c| c.slug == collection) {
        for field in &def.fields {
            if field.required && data.get(&field.name).is_none_or(|v| v.is_null()) {
                return Err(bad_request(&format!("字段 '{}' 为必填", field.name)));
            }
        }
    }
    Ok(())
}

/// 校验字段级写入权限；owner 语义在写入上下文按匿名处理。
/// 对 auth 集合的 roles 字段强制管理员权限，防止通过配置遗漏实现自我提权。
fn validate_write_access(def: &Collection, principal: &Principal, data: &Value) -> ApiResult<()> {
    let is_admin = principal.has_role("admin");
    for field in &def.fields {
        if data.get(&field.name).is_none() {
            continue;
        }
        // 兜底：认证集合的角色字段只能由管理员写入
        if def.auth && field.name == "roles" && !is_admin {
            return Err(forbidden("字段 'roles' 只允许管理员写入"));
        }
        if let Some(rule) = &field.write_access
            && !principal.is_allowed(rule, None)
        {
            return Err(forbidden(&format!("字段 '{}' 不允许写入", field.name)));
        }
    }
    Ok(())
}

/// 把 PATCH 请求体合并到现有数据，保留未提交字段（含 private 字段）。
fn merge_patch(existing: &Value, patch: &Value) -> Value {
    let mut merged = existing.clone();
    if let (Some(base), Some(patch_object)) = (merged.as_object_mut(), patch.as_object()) {
        for (key, value) in patch_object {
            base.insert(key.clone(), value.clone());
        }
    }
    merged
}

/// 检查配置为 unique 的标量字段是否与已有文档冲突。
async fn validate_unique(
    state: &AppState,
    collection: &str,
    data: &Value,
    exclude_id: Option<&str>,
) -> ApiResult<()> {
    let Some(def) = state.config.collections.iter().find(|c| c.slug == collection) else {
        return Ok(());
    };
    for field in def.fields.iter().filter(|field| field.unique) {
        let Some(value) = data.get(&field.name) else {
            continue;
        };
        let text = match value {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            Value::Bool(flag) => flag.to_string(),
            _ => continue,
        };
        let matches = state
            .repo
            .find_by_field(collection, &field.name, &text)
            .await
            .map_err(internal_error)?;
        if matches
            .iter()
            .any(|doc| Some(doc.doc_id.as_str()) != exclude_id)
        {
            return Err(bad_request(&format!(
                "字段 '{}' 的值 '{}' 已存在",
                field.name, text
            )));
        }
    }
    Ok(())
}
