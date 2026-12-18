use crate::{cache::RedisCache, error::AppError};
use redis::{AsyncCommands, Script};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct RefreshSessionRecord {
    pub user_id: Uuid,
    pub tenant_id: Uuid,
    pub family_id: Uuid,
}

#[derive(Debug, Clone)]
pub enum RefreshRotationResult {
    RotatedFrom(RefreshSessionRecord),
    Reused(RefreshSessionRecord),
    Missing,
}

const ROTATE_LUA: &str = r#"
local status = redis.call('HGET', KEYS[1], 'status')
if not status then
  return {'MISSING'}
end
local user_id = redis.call('HGET', KEYS[1], 'user_id')
local tenant_id = redis.call('HGET', KEYS[1], 'tenant_id')
local family_id = redis.call('HGET', KEYS[1], 'family_id')
if status == 'rotated' then
  return {'REUSED', user_id, tenant_id, family_id}
end
redis.call('HSET', KEYS[1], 'status', 'rotated')
return {'OK', user_id, tenant_id, family_id}
"#;

impl RedisCache {
    pub async fn store_refresh_token(
        &self,
        token_hash: &str,
        record: &RefreshSessionRecord,
        ttl_seconds: i64,
    ) -> Result<(), AppError> {
        let mut conn = self.conn_clone();
        let key = refresh_token_key(token_hash);
        let fam_key = refresh_family_key(record.family_id);
        let user_fam_key = user_families_key(record.tenant_id, record.user_id);

        let _: () = redis::pipe()
            .atomic()
            .hset_multiple(
                &key,
                &[
                    ("user_id", record.user_id.to_string()),
                    ("tenant_id", record.tenant_id.to_string()),
                    ("family_id", record.family_id.to_string()),
                    ("status", "active".to_string()),
                ],
            )
            .expire(&key, ttl_seconds)
            .sadd(&fam_key, token_hash)
            .expire(&fam_key, ttl_seconds)
            .sadd(&user_fam_key, record.family_id.to_string())
            .expire(&user_fam_key, ttl_seconds)
            .query_async(&mut conn)
            .await?;
        Ok(())
    }

    pub async fn consume_refresh_for_rotation(
        &self,
        token_hash: &str,
    ) -> Result<RefreshRotationResult, AppError> {
        let mut conn = self.conn_clone();
        let key = refresh_token_key(token_hash);
        let script = Script::new(ROTATE_LUA);
        let reply: Vec<String> = script.key(&key).invoke_async(&mut conn).await?;

        match reply.first().map(String::as_str) {
            Some("OK") => parse_session_reply(&reply).map(RefreshRotationResult::RotatedFrom),
            Some("REUSED") => parse_session_reply(&reply).map(RefreshRotationResult::Reused),
            _ => Ok(RefreshRotationResult::Missing),
        }
    }

    pub async fn get_refresh_session(
        &self,
        token_hash: &str,
    ) -> Result<Option<RefreshSessionRecord>, AppError> {
        let mut conn = self.conn_clone();
        let key = refresh_token_key(token_hash);
        let map: std::collections::HashMap<String, String> = conn.hgetall(&key).await?;
        if map.is_empty() {
            return Ok(None);
        }
        let user_id = parse_uuid_field(map.get("user_id").map(String::as_str))?;
        let tenant_id = parse_uuid_field(map.get("tenant_id").map(String::as_str))?;
        let family_id = parse_uuid_field(map.get("family_id").map(String::as_str))?;
        Ok(Some(RefreshSessionRecord {
            user_id,
            tenant_id,
            family_id,
        }))
    }

    pub async fn revoke_refresh_family(&self, family_id: Uuid) -> Result<(), AppError> {
        let mut conn = self.conn_clone();
        let fam_key = refresh_family_key(family_id);
        let hashes: Vec<String> = conn.smembers(&fam_key).await?;
        let mut keys_to_del: Vec<String> =
            hashes.into_iter().map(|h| refresh_token_key(&h)).collect();
        keys_to_del.push(fam_key);
        let _: usize = conn.del(keys_to_del).await?;
        Ok(())
    }

    pub async fn revoke_all_user_sessions(
        &self,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<(), AppError> {
        let mut conn = self.conn_clone();
        let user_fam_key = user_families_key(tenant_id, user_id);
        let families: Vec<String> = conn.smembers(&user_fam_key).await?;
        for raw_fam in families {
            if let Ok(fam_id) = Uuid::parse_str(&raw_fam) {
                self.revoke_refresh_family(fam_id).await?;
            }
        }
        let _: usize = conn.del(&user_fam_key).await?;
        Ok(())
    }
}

fn parse_session_reply(reply: &[String]) -> Result<RefreshSessionRecord, AppError> {
    let user_id = parse_uuid_field(reply.get(1).map(String::as_str))?;
    let tenant_id = parse_uuid_field(reply.get(2).map(String::as_str))?;
    let family_id = parse_uuid_field(reply.get(3).map(String::as_str))?;
    Ok(RefreshSessionRecord {
        user_id,
        tenant_id,
        family_id,
    })
}

fn parse_uuid_field(val: Option<&str>) -> Result<Uuid, AppError> {
    let raw = val.ok_or_else(|| AppError::Internal("missing session field in redis".into()))?;
    Uuid::parse_str(raw).map_err(|err| AppError::Internal(format!("invalid session uuid: {err}")))
}

fn refresh_token_key(token_hash: &str) -> String {
    format!("auth:refresh:{token_hash}")
}

fn refresh_family_key(family_id: Uuid) -> String {
    format!("auth:refresh_family:{family_id}")
}

fn user_families_key(tenant_id: Uuid, user_id: Uuid) -> String {
    format!("auth:user_families:{tenant_id}:{user_id}")
}
