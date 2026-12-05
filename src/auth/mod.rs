use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone)]
pub struct AuthConfig {
    pub secret: String,
    pub token_ttl: u64,
}

impl AuthConfig {
    /// 生产构建必须从环境变量读取密钥，避免默认密钥导致 JWT 可伪造。
    pub fn from_env() -> Result<Self, String> {
        let secret = std::env::var("CMS_JWT_SECRET")
            .map_err(|_| "缺少 CMS_JWT_SECRET：必须设置 JWT 密钥".to_string())?;
        if secret.len() < 16 {
            return Err("CMS_JWT_SECRET 长度至少 16 字符".to_string());
        }
        let token_ttl = std::env::var("CMS_JWT_TTL")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(24 * 3600);
        Ok(Self { secret, token_ttl })
    }

    /// 仅供本地开发与单元测试使用。
    pub fn development() -> Self {
        Self {
            secret: "cratel-cms-dev-secret-change-me".to_string(),
            token_ttl: 24 * 3600,
        }
    }
}

impl Default for AuthConfig {
    fn default() -> Self {
        if cfg!(debug_assertions) {
            Self::development()
        } else {
            Self::from_env().unwrap_or_else(|error| panic!("{error}"))
        }
    }
}

/// Payload 风格的最小 JWT claims：只标识用户和会话，不携带角色。
/// 角色、权限从数据库实时读取，token 只作为会话凭证。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    /// 用户文档 ID
    pub sub: String,
    /// 会话 ID（对应用户文档 sessions 中的记录）
    pub sid: String,
    pub iat: u64,
    pub exp: u64,
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn hash_password(password: &str) -> Result<String, String> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|e| e.to_string())
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub fn issue_token(
    user_id: &str,
    session_id: &str,
    config: &AuthConfig,
) -> Result<String, String> {
    let now = unix_now();
    let claims = Claims {
        sub: user_id.to_string(),
        sid: session_id.to_string(),
        iat: now,
        exp: now + config.token_ttl,
    };
    let key = EncodingKey::from_secret(config.secret.as_bytes()).map_err(|e| e.to_string())?;
    encode(&Header::new(Algorithm::HS256), &claims, &key).map_err(|e| e.to_string())
}

/// 生成会话 ID（ULID，按时间排序）
pub fn new_session_id() -> String {
    ulid::Ulid::generate().to_string()
}

pub fn verify_token(token: &str, config: &AuthConfig) -> Result<Claims, String> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.set_required_spec_claims(&["sub", "exp"]);
    let key = DecodingKey::from_secret(config.secret.as_bytes()).map_err(|e| e.to_string())?;
    decode::<Claims>(token, &key, &validation)
        .map(|data| data.claims)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_hash_roundtrip_and_rejection() {
        let hash = hash_password("correct horse battery staple").unwrap();
        assert!(hash.starts_with("$argon2"));
        assert!(verify_password("correct horse battery staple", &hash));
        assert!(!verify_password("wrong password", &hash));
        assert!(!verify_password("anything", "not-a-hash"));
    }

    #[test]
    fn token_roundtrip_and_tamper_rejection() {
        let config = AuthConfig::development();
        let token = issue_token("user-1", "session-1", &config).unwrap();
        let claims = verify_token(&token, &config).unwrap();
        assert_eq!(claims.sub, "user-1");
        assert_eq!(claims.sid, "session-1");

        assert!(verify_token("garbage", &config).is_err());
        let other = AuthConfig {
            secret: "different-secret-with-length".to_string(),
            ..AuthConfig::development()
        };
        assert!(verify_token(&token, &other).is_err());
    }
}
