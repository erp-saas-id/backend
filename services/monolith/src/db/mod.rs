pub mod tenant_tx;

use crate::error::AppError;
use secrecy::{ExposeSecret, SecretString};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::time::Duration;

pub use tenant_tx::TenantTx;

pub async fn create_pg_pool(database_url: &SecretString) -> Result<PgPool, AppError> {
    PgPoolOptions::new()
        .max_connections(20)
        .min_connections(1)
        .acquire_timeout(Duration::from_secs(5))
        .connect(database_url.expose_secret())
        .await
        .map_err(|err| AppError::Internal(format!("database connection failed: {err}")))
}
