use crate::{cache::RedisCache, error::AppError};
use redis::AsyncCommands;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

const RBAC_CACHE_TTL_SECONDS: u64 = 600;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedUserAuth {
    pub is_active: bool,
    pub roles: Vec<String>,
    pub permissions: HashSet<String>,
}

impl RedisCache {
    pub async fn get_user_auth(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<CachedUserAuth>, AppError> {
        let mut conn = self.conn_clone();
        let key = user_perms_key(tenant_id, user_id);
        let raw: Option<String> = conn.get(&key).await?;
        match raw {
            Some(payload) => match serde_json::from_str::<CachedUserAuth>(&payload) {
                Ok(auth) => Ok(Some(auth)),
                Err(err) => {
                    tracing::warn!(key = %key, error = %err, "corrupt rbac cache payload, evicting");
                    let _: usize = conn.del(&key).await?;
                    Ok(None)
                }
            },
            None => Ok(None),
        }
    }

    pub async fn set_user_auth(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
        data: &CachedUserAuth,
    ) -> Result<(), AppError> {
        let mut conn = self.conn_clone();
        let key = user_perms_key(tenant_id, user_id);
        let payload = serde_json::to_string(data)?;
        let _: () = conn.set_ex(&key, payload, RBAC_CACHE_TTL_SECONDS).await?;
        Ok(())
    }

    pub async fn invalidate_user_auth(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<(), AppError> {
        let mut conn = self.conn_clone();
        let key = user_perms_key(tenant_id, user_id);
        let _: usize = conn.del(&key).await?;
        Ok(())
    }

    pub async fn invalidate_users_auth(
        &self,
        tenant_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<(), AppError> {
        if user_ids.is_empty() {
            return Ok(());
        }
        let mut conn = self.conn_clone();
        let keys: Vec<String> = user_ids
            .iter()
            .map(|uid| user_perms_key(tenant_id, *uid))
            .collect();
        let _: usize = conn.del(keys).await?;
        Ok(())
    }
}

fn user_perms_key(tenant_id: Uuid, user_id: Uuid) -> String {
    format!("rbac:user_perms:{tenant_id}:{user_id}")
}
