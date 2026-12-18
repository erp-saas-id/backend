use crate::error::AppError;
use redis::{AsyncCommands, aio::ConnectionManager};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const TENANT_CACHE_TTL_SECONDS: u64 = 600;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedTenant {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub is_active: bool,
}

#[derive(Clone)]
pub struct RedisCache {
    conn: ConnectionManager,
}

impl RedisCache {
    pub(crate) fn conn_clone(&self) -> ConnectionManager {
        self.conn.clone()
    }

    pub async fn new(redis_url: &SecretString) -> Result<Self, AppError> {
        let client = redis::Client::open(redis_url.expose_secret())?;
        let conn = ConnectionManager::new(client).await?;
        Ok(Self { conn })
    }

    pub async fn ping(&self) -> Result<(), AppError> {
        let mut conn = self.conn.clone();
        let pong: String = redis::cmd("PING").query_async(&mut conn).await?;
        if pong != "PONG" {
            return Err(AppError::Internal(format!(
                "unexpected redis ping reply: {pong}"
            )));
        }
        Ok(())
    }

    pub async fn get_tenant_by_slug(&self, slug: &str) -> Result<Option<CachedTenant>, AppError> {
        let mut conn = self.conn.clone();
        let key = tenant_slug_key(slug);
        let raw: Option<String> = conn.get(&key).await?;
        match raw {
            Some(payload) => match serde_json::from_str::<CachedTenant>(&payload) {
                Ok(tenant) => Ok(Some(tenant)),
                Err(err) => {
                    tracing::warn!(key = %key, error = %err, "corrupt tenant cache payload, evicting");
                    let _: usize = conn.del(&key).await?;
                    Ok(None)
                }
            },
            None => Ok(None),
        }
    }

    pub async fn set_tenant_by_slug(&self, tenant: &CachedTenant) -> Result<(), AppError> {
        let mut conn = self.conn.clone();
        let key = tenant_slug_key(&tenant.slug);
        let payload = serde_json::to_string(tenant)?;
        let _: () = conn.set_ex(&key, payload, TENANT_CACHE_TTL_SECONDS).await?;
        Ok(())
    }

    pub async fn invalidate_tenant_by_slug(&self, slug: &str) -> Result<(), AppError> {
        let mut conn = self.conn.clone();
        let key = tenant_slug_key(slug);
        let _: usize = conn.del(&key).await?;
        Ok(())
    }
}

fn tenant_slug_key(slug: &str) -> String {
    format!("tenant:slug:{slug}")
}
