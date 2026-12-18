#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use erp_backend::{AppConfig, AppState, build_router, cache::RedisCache, db::create_pg_pool};
use http_body_util::BodyExt;
use secrecy::SecretString;
use serde_json::{Value, json};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::env;
use tower::ServiceExt;

pub struct TestContext {
    pub app_pool: PgPool,
    pub admin_pool: PgPool,
    pub redis: RedisCache,
    pub state: AppState,
    pub router: Router,
}

impl TestContext {
    pub async fn new() -> Self {
        let _ = dotenvy::dotenv();
        let mut config = AppConfig::from_env().expect("failed to load base config");

        if let Ok(test_db) = env::var("TEST_DATABASE_URL")
            && !test_db.trim().is_empty()
        {
            config.database_url = SecretString::from(test_db);
        }
        let test_redis_url = resolve_test_redis_url(
            env::var("TEST_REDIS_URL").ok().as_deref(),
            env::var("REDIS_URL").ok().as_deref(),
        );
        config.redis_url = SecretString::from(test_redis_url);

        let admin_url = env::var("TEST_MIGRATION_DATABASE_URL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| env::var("MIGRATION_DATABASE_URL").ok())
            .expect("TEST_MIGRATION_DATABASE_URL or MIGRATION_DATABASE_URL must be set");

        let admin_pool = PgPoolOptions::new()
            .max_connections(5)
            .connect(&admin_url)
            .await
            .expect("failed connecting admin test pool");

        sqlx::migrate!("./migrations")
            .run(&admin_pool)
            .await
            .expect("failed running migrations on test database");

        let app_pool = create_pg_pool(&config.database_url)
            .await
            .expect("failed connecting app test pool");
        let redis = RedisCache::new(&config.redis_url)
            .await
            .expect("failed connecting test redis");

        let state = AppState::new(config, app_pool.clone(), redis.clone());
        let router = build_router(state.clone());

        let ctx = Self {
            app_pool,
            admin_pool,
            redis,
            state,
            router,
        };
        ctx.reset().await;
        ctx
    }

    pub async fn reset(&self) {
        sqlx::raw_sql(
            "TRUNCATE TABLE journal_lines, journal_entries, invoice_items, invoices, \
             audit_logs, stock_movements, warehouse_stocks, warehouses, products, \
             accounts, user_roles, role_permissions, roles, users, tenants CASCADE",
        )
        .execute(&self.admin_pool)
        .await
        .expect("failed truncating test database tables");
    }

    pub fn build_state_with_trust_header(&self, trust: bool) -> AppState {
        let mut cfg = (*self.state.config).clone();
        cfg.trust_tenant_header = trust;
        AppState::new(cfg, self.app_pool.clone(), self.redis.clone())
    }
}

pub async fn send_request(router: &Router, req: Request<Body>) -> (StatusCode, HeaderMap, Value) {
    let response = router
        .clone()
        .oneshot(req)
        .await
        .expect("router request failed");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("failed reading response body")
        .to_bytes();

    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("response body is not valid JSON")
    };
    (status, headers, json)
}

pub fn json_request(
    method: Method,
    uri: &str,
    host: &str,
    cookies: Option<&str>,
    body: Option<Value>,
) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, host);

    if let Some(cookie_hdr) = cookies {
        builder = builder.header(header::COOKIE, cookie_hdr);
    }

    match body {
        Some(payload) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(payload.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    }
}

pub fn extract_cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find_map(|raw| {
            let pair = raw.split(';').next()?.trim();
            let (k, v) = pair.split_once('=')?;
            if k == name && !v.is_empty() {
                Some(v.to_string())
            } else {
                None
            }
        })
}

pub async fn register_tenant(
    ctx: &TestContext,
    name: &str,
    slug: &str,
    email: &str,
    password: &str,
) -> Value {
    ctx.redis.invalidate_tenant_by_slug(slug).await.unwrap();
    let req = json_request(
        Method::POST,
        "/api/v1/auth/register",
        "localhost:28080",
        None,
        Some(json!({
            "tenantName": name,
            "tenantSlug": slug,
            "adminName": format!("{name} Owner"),
            "adminEmail": email,
            "adminPassword": password
        })),
    );
    let (status, _, body) = send_request(&ctx.router, req).await;
    assert_eq!(status, StatusCode::CREATED, "register failed: {body}");
    body["data"].clone()
}

pub async fn login_cookies(
    ctx: &TestContext,
    slug: &str,
    email: &str,
    password: &str,
) -> (String, String, Value) {
    let host = format!("{slug}.localhost:28080");
    let req = json_request(
        Method::POST,
        "/api/v1/auth/login",
        &host,
        None,
        Some(json!({ "email": email, "password": password })),
    );
    let (status, headers, body) = send_request(&ctx.router, req).await;
    assert_eq!(status, StatusCode::OK, "login failed: {body}");
    let access = extract_cookie_value(&headers, "access_token").expect("missing access_token");
    let refresh = extract_cookie_value(&headers, "refresh_token").expect("missing refresh_token");
    (access, refresh, body)
}

pub fn resolve_test_redis_url(test_redis_url: Option<&str>, redis_url: Option<&str>) -> String {
    if let Some(explicit) = test_redis_url.map(str::trim).filter(|v| !v.is_empty()) {
        return explicit.to_string();
    }
    if let Some(base) = redis_url.map(str::trim).filter(|v| !v.is_empty()) {
        let (without_query, query) = match base.split_once('?') {
            Some((prefix, q)) => (prefix, Some(q)),
            None => (base, None),
        };
        let base_path = match without_query.split_once("://") {
            Some((scheme, rest)) => {
                let authority = rest.split('/').next().unwrap_or(rest);
                format!("{scheme}://{authority}/1")
            }
            None => format!("{}/1", without_query.trim_end_matches('/')),
        };
        return match query {
            Some(q) if !q.is_empty() => format!("{base_path}?{q}"),
            _ => base_path,
        };
    }
    "redis://127.0.0.1:26379/1".to_string()
}

#[cfg(test)]
mod tests {
    use super::resolve_test_redis_url;

    #[test]
    fn explicit_test_redis_url_takes_precedence() {
        assert_eq!(
            resolve_test_redis_url(
                Some("  redis://127.0.0.1:26379/5  "),
                Some("redis://127.0.0.1:26379/0"),
            ),
            "redis://127.0.0.1:26379/5"
        );
    }

    #[test]
    fn derives_db_one_from_redis_url_without_or_with_db_path() {
        assert_eq!(
            resolve_test_redis_url(None, Some("redis://127.0.0.1:26379")),
            "redis://127.0.0.1:26379/1"
        );
        assert_eq!(
            resolve_test_redis_url(Some("   "), Some("redis://127.0.0.1:26379/0")),
            "redis://127.0.0.1:26379/1"
        );
    }

    #[test]
    fn preserves_credentials_scheme_and_query_string_when_deriving_db_one() {
        assert_eq!(
            resolve_test_redis_url(
                None,
                Some("rediss://user:secret@cache.internal:26379/3?protocol=resp3"),
            ),
            "rediss://user:secret@cache.internal:26379/1?protocol=resp3"
        );
    }

    #[test]
    fn falls_back_to_project_compose_redis_port_when_unset() {
        assert_eq!(
            resolve_test_redis_url(None, None),
            "redis://127.0.0.1:26379/1"
        );
        assert_eq!(
            resolve_test_redis_url(Some(""), Some("  ")),
            "redis://127.0.0.1:26379/1"
        );
    }
}
