use crate::{db::TenantTx, error::AppError, modules::tenant::dto::TenantProfile};
use uuid::Uuid;

pub struct TenantRepo;

impl TenantRepo {
    pub async fn find_by_id(
        tx: &mut TenantTx<'_>,
        tenant_id: Uuid,
    ) -> Result<TenantProfile, AppError> {
        let row: Option<TenantProfile> = sqlx::query_as(
            "SELECT id, name, slug, is_active, created_at, updated_at FROM tenants WHERE id = $1",
        )
        .bind(tenant_id)
        .fetch_optional(tx.conn())
        .await?;

        row.ok_or_else(|| AppError::NotFound("Tenant tidak ditemukan.".to_string()))
    }

    pub async fn update_name(
        tx: &mut TenantTx<'_>,
        tenant_id: Uuid,
        name: &str,
    ) -> Result<TenantProfile, AppError> {
        let row: Option<TenantProfile> = sqlx::query_as(
            "UPDATE tenants SET name = $1, updated_at = now() WHERE id = $2 \
             RETURNING id, name, slug, is_active, created_at, updated_at",
        )
        .bind(name)
        .bind(tenant_id)
        .fetch_optional(tx.conn())
        .await?;

        row.ok_or_else(|| AppError::NotFound("Tenant tidak ditemukan.".to_string()))
    }
}
