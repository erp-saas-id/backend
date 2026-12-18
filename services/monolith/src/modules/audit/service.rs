use crate::{
    db::TenantTx,
    error::AppError,
    modules::audit::{
        dto::{AuditLogItem, AuditLogQuery},
        repo::AuditRepo,
    },
    state::AppState,
};
use uuid::Uuid;

pub struct AuditService;

impl AuditService {
    pub async fn list_logs(
        state: &AppState,
        tenant_id: Uuid,
        query: &AuditLogQuery,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<AuditLogItem>, i64), AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let res = AuditRepo::list(&mut tx, query, limit, offset).await?;
        tx.commit().await?;
        Ok(res)
    }
}
