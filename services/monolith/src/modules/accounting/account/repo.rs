use crate::{
    db::TenantTx,
    error::AppError,
    modules::accounting::account::dto::{AccountItem, AccountQuery},
};
use uuid::Uuid;

pub struct AccountRepo;

impl AccountRepo {
    pub async fn list(
        tx: &mut TenantTx<'_>,
        query: &AccountQuery,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<AccountItem>, i64), AppError> {
        let acc_type = query.account_type.map(|t| t.as_str());

        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM accounts \
             WHERE ($1::text IS NULL OR account_type = $1) \
               AND ($2::boolean IS NULL OR is_active = $2)",
        )
        .bind(acc_type)
        .bind(query.is_active)
        .fetch_one(tx.conn())
        .await?;

        let items: Vec<AccountItem> = sqlx::query_as(
            "SELECT id, code, name, account_type, is_system, is_active, created_at, updated_at \
             FROM accounts \
             WHERE ($1::text IS NULL OR account_type = $1) \
               AND ($2::boolean IS NULL OR is_active = $2) \
             ORDER BY code ASC LIMIT $3 OFFSET $4",
        )
        .bind(acc_type)
        .bind(query.is_active)
        .bind(limit)
        .bind(offset)
        .fetch_all(tx.conn())
        .await?;

        Ok((items, total))
    }

    pub async fn find_by_id(
        tx: &mut TenantTx<'_>,
        account_id: Uuid,
    ) -> Result<AccountItem, AppError> {
        let row: Option<AccountItem> = sqlx::query_as(
            "SELECT id, code, name, account_type, is_system, is_active, created_at, updated_at \
             FROM accounts WHERE id = $1",
        )
        .bind(account_id)
        .fetch_optional(tx.conn())
        .await?;

        row.ok_or_else(|| AppError::NotFound("Akun tidak ditemukan.".to_string()))
    }

    pub async fn find_by_code(tx: &mut TenantTx<'_>, code: &str) -> Result<AccountItem, AppError> {
        let row: Option<AccountItem> = sqlx::query_as(
            "SELECT id, code, name, account_type, is_system, is_active, created_at, updated_at \
             FROM accounts WHERE code = $1",
        )
        .bind(code)
        .fetch_optional(tx.conn())
        .await?;

        row.ok_or_else(|| AppError::NotFound(format!("Akun dengan kode '{code}' tidak ditemukan.")))
    }

    pub async fn lock_for_update(
        tx: &mut TenantTx<'_>,
        account_id: Uuid,
    ) -> Result<AccountItem, AppError> {
        let row: Option<AccountItem> = sqlx::query_as(
            "SELECT id, code, name, account_type, is_system, is_active, created_at, updated_at \
             FROM accounts WHERE id = $1 FOR UPDATE",
        )
        .bind(account_id)
        .fetch_optional(tx.conn())
        .await?;

        row.ok_or_else(|| AppError::NotFound("Akun tidak ditemukan.".to_string()))
    }

    pub async fn create(
        tx: &mut TenantTx<'_>,
        account_id: Uuid,
        code: &str,
        name: &str,
        account_type: &str,
    ) -> Result<AccountItem, AppError> {
        let tenant_id = tx.tenant_id();
        let item: AccountItem = sqlx::query_as(
            "INSERT INTO accounts (id, tenant_id, code, name, account_type, is_system, is_active) \
             VALUES ($1, $2, $3, $4, $5, false, true) \
             RETURNING id, code, name, account_type, is_system, is_active, created_at, updated_at",
        )
        .bind(account_id)
        .bind(tenant_id)
        .bind(code)
        .bind(name)
        .bind(account_type)
        .fetch_one(tx.conn())
        .await?;

        Ok(item)
    }

    pub async fn update(
        tx: &mut TenantTx<'_>,
        account_id: Uuid,
        code: &str,
        name: &str,
        is_active: bool,
    ) -> Result<AccountItem, AppError> {
        let item: AccountItem = sqlx::query_as(
            "UPDATE accounts SET code = $1, name = $2, is_active = $3, updated_at = now() \
             WHERE id = $4 \
             RETURNING id, code, name, account_type, is_system, is_active, created_at, updated_at",
        )
        .bind(code)
        .bind(name)
        .bind(is_active)
        .bind(account_id)
        .fetch_one(tx.conn())
        .await?;

        Ok(item)
    }

    pub async fn is_used_in_journals(
        tx: &mut TenantTx<'_>,
        account_id: Uuid,
    ) -> Result<bool, AppError> {
        let used: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM journal_lines WHERE account_id = $1)")
                .bind(account_id)
                .fetch_one(tx.conn())
                .await?;
        Ok(used)
    }

    pub async fn delete(tx: &mut TenantTx<'_>, account_id: Uuid) -> Result<(), AppError> {
        sqlx::query("DELETE FROM accounts WHERE id = $1")
            .bind(account_id)
            .execute(tx.conn())
            .await?;
        Ok(())
    }
}
