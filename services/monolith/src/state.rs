use crate::{cache::RedisCache, config::AppConfig};
use sqlx::PgPool;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub db: PgPool,
    pub redis: RedisCache,
}

impl AppState {
    pub fn new(config: AppConfig, db: PgPool, redis: RedisCache) -> Self {
        Self {
            config: Arc::new(config),
            db,
            redis,
        }
    }
}
