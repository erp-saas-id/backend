use crate::{
    db::TenantTx,
    error::AppError,
    modules::audit::dto::{AuditLogItem, AuditLogQuery},
};
use serde_json::Value;
use uuid::Uuid;

pub struct AuditRepo;

impl AuditRepo {
    pub async fn record(
        tx: &mut TenantTx<'_>,
        actor_id: Option<Uuid>,
        entity_type: &str,
        entity_id: Option<Uuid>,
        action: &str,
        request_id: Option<&str>,
        metadata: Value,
    ) -> Result<(), AppError> {
        let tenant_id = tx.tenant_id();
        sqlx::query(
            "INSERT INTO audit_logs (id, tenant_id, actor_id, entity_type, entity_id, action, request_id, metadata) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::now_v7())
        .bind(tenant_id)
        .bind(actor_id)
        .bind(entity_type)
        .bind(entity_id)
        .bind(action)
        .bind(request_id)
        .bind(metadata)
        .execute(tx.conn())
        .await?;
        Ok(())
    }

    pub async fn list(
        tx: &mut TenantTx<'_>,
        query: &AuditLogQuery,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<AuditLogItem>, i64), AppError> {
        let entity_type = query.entity_type.as_deref().map(str::trim);
        let action = query.action.as_deref().map(str::trim);

        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM audit_logs \
             WHERE ($1::text IS NULL OR entity_type = $1) \
               AND ($2::uuid IS NULL OR entity_id = $2) \
               AND ($3::text IS NULL OR action = $3) \
               AND ($4::uuid IS NULL OR actor_id = $4)",
        )
        .bind(entity_type)
        .bind(query.entity_id)
        .bind(action)
        .bind(query.actor_id)
        .fetch_one(tx.conn())
        .await?;

        let items: Vec<AuditLogItem> = sqlx::query_as(
            "SELECT id, actor_id, entity_type, entity_id, action, request_id, metadata, created_at \
             FROM audit_logs \
             WHERE ($1::text IS NULL OR entity_type = $1) \
               AND ($2::uuid IS NULL OR entity_id = $2) \
               AND ($3::text IS NULL OR action = $3) \
               AND ($4::uuid IS NULL OR actor_id = $4) \
             ORDER BY created_at DESC LIMIT $5 OFFSET $6",
        )
        .bind(entity_type)
        .bind(query.entity_id)
        .bind(action)
        .bind(query.actor_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(tx.conn())
        .await?;

        Ok((items, total))
    }
}
