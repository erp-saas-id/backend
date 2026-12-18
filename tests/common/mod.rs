#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Request, StatusCode},
};
use erp_backend::{AppConfig, AppState, build_router, cache::RedisCache, db::create_pg_pool};
use http_body_util::BodyExt;
use secrecy::SecretString;
use serde_json::Value;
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
        let test_redis_url = env::var("TEST_REDIS_URL")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "redis://127.0.0.1:6379/1".to_string());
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
            "TRUNCATE TABLE accounts, user_roles, role_permissions, roles, users, tenants CASCADE",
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
