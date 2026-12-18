use crate::{
    db::TenantTx,
    error::AppError,
    modules::tenant::{
        dto::{TenantProfile, UpdateTenantDto},
        repo::TenantRepo,
    },
    state::AppState,
};
use uuid::Uuid;

pub struct TenantService;

impl TenantService {
    pub async fn get_profile(state: &AppState, tenant_id: Uuid) -> Result<TenantProfile, AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let profile = TenantRepo::find_by_id(&mut tx, tenant_id).await?;
        tx.commit().await?;
        Ok(profile)
    }

    pub async fn update_profile(
        state: &AppState,
        tenant_id: Uuid,
        dto: UpdateTenantDto,
    ) -> Result<TenantProfile, AppError> {
        let trimmed = dto.name.trim();
        if trimmed.len() < 2 {
            return Err(AppError::BadRequest(
                "Nama tenant minimal 2 karakter.".to_string(),
            ));
        }

        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let updated = TenantRepo::update_name(&mut tx, tenant_id, trimmed).await?;
        tx.commit().await?;

        state.redis.invalidate_tenant_by_slug(&updated.slug).await?;
        Ok(updated)
    }
}
