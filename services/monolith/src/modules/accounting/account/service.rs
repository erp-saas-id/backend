use crate::{
    db::TenantTx,
    error::AppError,
    http::AuthUser,
    modules::{
        accounting::account::{
            dto::{AccountItem, AccountQuery, CreateAccountDto, UpdateAccountDto},
            repo::AccountRepo,
        },
        audit::repo::AuditRepo,
    },
    state::AppState,
};
use serde_json::json;
use uuid::Uuid;

pub struct AccountService;

impl AccountService {
    pub async fn list(
        state: &AppState,
        tenant_id: Uuid,
        query: &AccountQuery,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<AccountItem>, i64), AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let res = AccountRepo::list(&mut tx, query, limit, offset).await?;
        tx.commit().await?;
        Ok(res)
    }

    pub async fn get(
        state: &AppState,
        tenant_id: Uuid,
        account_id: Uuid,
    ) -> Result<AccountItem, AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let item = AccountRepo::find_by_id(&mut tx, account_id).await?;
        tx.commit().await?;
        Ok(item)
    }

    pub async fn create(
        state: &AppState,
        auth_user: &AuthUser,
        dto: CreateAccountDto,
    ) -> Result<AccountItem, AppError> {
        let code = dto.code.trim();
        let name = dto.name.trim();
        if code.is_empty() || name.len() < 2 {
            return Err(AppError::BadRequest(
                "Kode akun wajib diisi dan nama akun minimal 2 karakter.".to_string(),
            ));
        }

        let account_id = Uuid::now_v7();
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;
        let item =
            AccountRepo::create(&mut tx, account_id, code, name, dto.account_type.as_str()).await?;

        AuditRepo::record(
            &mut tx,
            Some(auth_user.user_id),
            "account",
            Some(item.id),
            "account.created",
            auth_user.request_id.as_deref(),
            json!({ "code": item.code, "type": item.account_type }),
        )
        .await?;

        tx.commit().await?;
        Ok(item)
    }

    pub async fn update(
        state: &AppState,
        auth_user: &AuthUser,
        account_id: Uuid,
        dto: UpdateAccountDto,
    ) -> Result<AccountItem, AppError> {
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;
        let current = AccountRepo::lock_for_update(&mut tx, account_id).await?;

        let code = dto
            .code
            .as_deref()
            .map(str::trim)
            .unwrap_or(current.code.as_str());
        let name = dto
            .name
            .as_deref()
            .map(str::trim)
            .unwrap_or(current.name.as_str());
        if code.is_empty() || name.len() < 2 {
            return Err(AppError::BadRequest(
                "Kode akun wajib diisi dan nama akun minimal 2 karakter.".to_string(),
            ));
        }
        let next_active = dto.is_active.unwrap_or(current.is_active);

        if current.is_system && (code != current.code || !next_active) {
            return Err(AppError::Conflict(
                "Akun sistem bawaan tidak dapat diubah kodenya atau dinonaktifkan.".to_string(),
            ));
        }

        let updated = AccountRepo::update(&mut tx, account_id, code, name, next_active).await?;
        AuditRepo::record(
            &mut tx,
            Some(auth_user.user_id),
            "account",
            Some(updated.id),
            "account.updated",
            auth_user.request_id.as_deref(),
            json!({ "code": updated.code }),
        )
        .await?;

        tx.commit().await?;
        Ok(updated)
    }

    pub async fn delete(
        state: &AppState,
        auth_user: &AuthUser,
        account_id: Uuid,
    ) -> Result<(), AppError> {
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;
        let current = AccountRepo::lock_for_update(&mut tx, account_id).await?;
        if current.is_system {
            return Err(AppError::Conflict(
                "Akun sistem bawaan tidak dapat dihapus.".to_string(),
            ));
        }
        if AccountRepo::is_used_in_journals(&mut tx, account_id).await? {
            return Err(AppError::Conflict(
                "Akun sudah memiliki riwayat jurnal akuntansi dan tidak dapat dihapus.".to_string(),
            ));
        }

        AccountRepo::delete(&mut tx, account_id).await?;
        AuditRepo::record(
            &mut tx,
            Some(auth_user.user_id),
            "account",
            Some(account_id),
            "account.deleted",
            auth_user.request_id.as_deref(),
            json!({ "code": current.code }),
        )
        .await?;

        tx.commit().await?;
        Ok(())
    }
}
