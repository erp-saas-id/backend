use secrecy::SecretString;
use std::env;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("missing required environment variable: {0}")]
    MissingVar(&'static str),
    #[error("invalid environment variable {0}: {1}")]
    InvalidVar(&'static str, String),
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub app_host: String,
    pub app_port: u16,
    pub base_domain: String,
    pub trust_tenant_header: bool,
    pub cookie_secure: bool,
    pub cors_allowed_scheme: String,
    pub database_url: SecretString,
    pub redis_url: SecretString,
    pub jwt_secret: SecretString,
    pub access_token_ttl_seconds: i64,
    pub refresh_token_ttl_seconds: i64,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        let app_host = env_or_default("APP_HOST", "127.0.0.1");
        let app_port = parse_u16("APP_PORT", 28080)?;
        let base_domain = env_or_default("BASE_DOMAIN", "localhost").to_ascii_lowercase();
        let trust_tenant_header = parse_bool("TRUST_TENANT_HEADER", true)?;
        let cookie_secure = parse_bool("COOKIE_SECURE", false)?;
        let cors_allowed_scheme =
            env_or_default("CORS_ALLOWED_SCHEME", "http").to_ascii_lowercase();

        let database_url = SecretString::from(require_non_empty("DATABASE_URL")?);
        let redis_url = SecretString::from(require_non_empty("REDIS_URL")?);

        let jwt_raw = require_non_empty("JWT_SECRET")?;
        validate_jwt_secret(&jwt_raw)?;
        let jwt_secret = SecretString::from(jwt_raw);

        let access_token_ttl_seconds = parse_positive_i64("ACCESS_TOKEN_TTL_SECONDS", 900)?;
        let refresh_token_ttl_seconds = parse_positive_i64("REFRESH_TOKEN_TTL_SECONDS", 604_800)?;

        Ok(Self {
            app_host,
            app_port,
            base_domain,
            trust_tenant_header,
            cookie_secure,
            cors_allowed_scheme,
            database_url,
            redis_url,
            jwt_secret,
            access_token_ttl_seconds,
            refresh_token_ttl_seconds,
        })
    }
}

fn require_non_empty(key: &'static str) -> Result<String, ConfigError> {
    let val = env::var(key).map_err(|_| ConfigError::MissingVar(key))?;
    if val.trim().is_empty() {
        return Err(ConfigError::InvalidVar(
            key,
            "must not be empty".to_string(),
        ));
    }
    Ok(val)
}

fn env_or_default(key: &'static str, default: &str) -> String {
    env::var(key)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn parse_u16(key: &'static str, default: u16) -> Result<u16, ConfigError> {
    match env::var(key) {
        Ok(raw) if !raw.trim().is_empty() => raw
            .trim()
            .parse::<u16>()
            .map_err(|e| ConfigError::InvalidVar(key, e.to_string())),
        _ => Ok(default),
    }
}

fn parse_bool(key: &'static str, default: bool) -> Result<bool, ConfigError> {
    match env::var(key) {
        Ok(raw) if !raw.trim().is_empty() => raw
            .trim()
            .parse::<bool>()
            .map_err(|e| ConfigError::InvalidVar(key, e.to_string())),
        _ => Ok(default),
    }
}

fn parse_positive_i64(key: &'static str, default: i64) -> Result<i64, ConfigError> {
    let val = match env::var(key) {
        Ok(raw) if !raw.trim().is_empty() => raw
            .trim()
            .parse::<i64>()
            .map_err(|e| ConfigError::InvalidVar(key, e.to_string()))?,
        _ => default,
    };
    if val <= 0 {
        return Err(ConfigError::InvalidVar(key, "must be positive".to_string()));
    }
    Ok(val)
}

fn validate_jwt_secret(secret: &str) -> Result<(), ConfigError> {
    if secret.len() < 32 {
        return Err(ConfigError::InvalidVar(
            "JWT_SECRET",
            "must be at least 32 bytes".to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn reject_short_jwt_secret() {
        assert!(validate_jwt_secret("short").is_err());
        assert!(validate_jwt_secret(&"a".repeat(32)).is_ok());
    }
}
