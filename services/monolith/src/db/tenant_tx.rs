use crate::error::AppError;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

pub struct TenantTx<'a> {
    inner: Transaction<'a, Postgres>,
    tenant_id: Uuid,
}

impl<'a> TenantTx<'a> {
    pub async fn begin(pool: &'a PgPool, tenant_id: Uuid) -> Result<Self, AppError> {
        let mut tx = pool.begin().await?;
        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await?;
        Ok(Self {
            inner: tx,
            tenant_id,
        })
    }

    pub fn tenant_id(&self) -> Uuid {
        self.tenant_id
    }

    pub fn conn(&mut self) -> &mut PgConnection {
        &mut self.inner
    }

    pub async fn commit(self) -> Result<(), AppError> {
        self.inner.commit().await?;
        Ok(())
    }

    pub async fn rollback(self) -> Result<(), AppError> {
        self.inner.rollback().await?;
        Ok(())
    }
}
