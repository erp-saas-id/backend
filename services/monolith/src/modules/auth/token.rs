use crate::{config::AppConfig, error::AppError};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::Utc;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation, decode, encode};
use rand::{RngCore, rngs::OsRng};
use secrecy::ExposeSecret;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessClaims {
    pub sub: Uuid,
    pub tenant_id: Uuid,
    pub jti: Uuid,
    pub typ: String,
    pub iat: i64,
    pub exp: i64,
}

pub fn issue_access_token(
    user_id: Uuid,
    tenant_id: Uuid,
    config: &AppConfig,
) -> Result<String, AppError> {
    let now = Utc::now().timestamp();
    let claims = AccessClaims {
        sub: user_id,
        tenant_id,
        jti: Uuid::now_v7(),
        typ: "access".to_string(),
        iat: now,
        exp: now + config.access_token_ttl_seconds,
    };

    encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(config.jwt_secret.expose_secret().as_bytes()),
    )
    .map_err(|err| AppError::Internal(format!("jwt encode failed: {err}")))
}

pub fn verify_access_token(token: &str, config: &AppConfig) -> Result<AccessClaims, AppError> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.validate_exp = true;

    let data = decode::<AccessClaims>(
        token,
        &DecodingKey::from_secret(config.jwt_secret.expose_secret().as_bytes()),
        &validation,
    )
    .map_err(|_| AppError::Unauthorized("Token akses kedaluwarsa atau tidak valid.".to_string()))?;

    if data.claims.typ != "access" {
        return Err(AppError::Unauthorized(
            "Tipe token tidak valid untuk otorisasi akses.".to_string(),
        ));
    }

    Ok(data.claims)
}

pub fn generate_opaque_refresh_token() -> (String, String) {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let raw = URL_SAFE_NO_PAD.encode(bytes);
    let hash = hash_refresh_token(&raw);
    (raw, hash)
}

pub fn hash_refresh_token(raw_token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw_token.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hex.push_str(&format!("{byte:02x}"));
    }
    hex
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use secrecy::SecretString;

    fn test_config() -> AppConfig {
        AppConfig {
            app_host: "127.0.0.1".to_string(),
            app_port: 28080,
            base_domain: "localhost".to_string(),
            trust_tenant_header: true,
            cookie_secure: false,
            cors_allowed_scheme: "http".to_string(),
            database_url: SecretString::from("postgres://unused"),
            redis_url: SecretString::from("redis://unused"),
            jwt_secret: SecretString::from("0123456789abcdef0123456789abcdef"),
            access_token_ttl_seconds: 900,
            refresh_token_ttl_seconds: 604800,
        }
    }

    #[test]
    fn issues_and_verifies_access_jwt_and_rejects_wrong_typ() {
        let cfg = test_config();
        let uid = Uuid::now_v7();
        let tid = Uuid::now_v7();
        let jwt = issue_access_token(uid, tid, &cfg).unwrap();
        let claims = verify_access_token(&jwt, &cfg).unwrap();
        assert_eq!(claims.sub, uid);
        assert_eq!(claims.tenant_id, tid);
        assert_eq!(claims.typ, "access");

        let now = Utc::now().timestamp();
        let fake = encode(
            &Header::new(Algorithm::HS256),
            &AccessClaims {
                sub: uid,
                tenant_id: tid,
                jti: Uuid::now_v7(),
                typ: "refresh".to_string(),
                iat: now,
                exp: now + 900,
            },
            &EncodingKey::from_secret(cfg.jwt_secret.expose_secret().as_bytes()),
        )
        .unwrap();
        assert!(matches!(
            verify_access_token(&fake, &cfg),
            Err(AppError::Unauthorized(_))
        ));
    }

    #[test]
    fn generates_distinct_opaque_tokens_with_deterministic_hash() {
        let (raw1, hash1) = generate_opaque_refresh_token();
        let (raw2, hash2) = generate_opaque_refresh_token();
        assert_ne!(raw1, raw2);
        assert_ne!(hash1, hash2);
        assert_eq!(hash1.len(), 64);
        assert_eq!(hash_refresh_token(&raw1), hash1);
    }
}
