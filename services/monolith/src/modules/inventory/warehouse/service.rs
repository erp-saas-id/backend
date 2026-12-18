use crate::{
    db::TenantTx,
    error::AppError,
    http::AuthUser,
    modules::{
        audit::repo::AuditRepo,
        inventory::warehouse::{
            dto::{CreateWarehouseDto, UpdateWarehouseDto, WarehouseItem, WarehouseStockItem},
            repo::WarehouseRepo,
        },
    },
    state::AppState,
};
use serde_json::json;
use uuid::Uuid;

pub struct WarehouseService;

impl WarehouseService {
    pub async fn list(
        state: &AppState,
        tenant_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<WarehouseItem>, i64), AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let res = WarehouseRepo::list(&mut tx, limit, offset).await?;
        tx.commit().await?;
        Ok(res)
    }

    pub async fn get(
        state: &AppState,
        tenant_id: Uuid,
        warehouse_id: Uuid,
    ) -> Result<WarehouseItem, AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let item = WarehouseRepo::find_by_id(&mut tx, warehouse_id).await?;
        tx.commit().await?;
        Ok(item)
    }

    pub async fn create(
        state: &AppState,
        auth_user: &AuthUser,
        dto: CreateWarehouseDto,
    ) -> Result<WarehouseItem, AppError> {
        let code = dto.code.trim();
        let name = dto.name.trim();
        if code.is_empty() || name.len() < 2 {
            return Err(AppError::BadRequest(
                "Kode gudang wajib diisi dan nama gudang minimal 2 karakter.".to_string(),
            ));
        }

        let warehouse_id = Uuid::now_v7();
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;
        let item =
            WarehouseRepo::create(&mut tx, warehouse_id, code, name, dto.address.trim()).await?;

        AuditRepo::record(
            &mut tx,
            Some(auth_user.user_id),
            "warehouse",
            Some(item.id),
            "warehouse.created",
            auth_user.request_id.as_deref(),
            json!({ "code": item.code, "name": item.name }),
        )
        .await?;

        tx.commit().await?;
        Ok(item)
    }

    pub async fn update(
        state: &AppState,
        auth_user: &AuthUser,
        warehouse_id: Uuid,
        dto: UpdateWarehouseDto,
    ) -> Result<WarehouseItem, AppError> {
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;
        let current = WarehouseRepo::lock_for_update(&mut tx, warehouse_id).await?;

        let name = dto
            .name
            .as_deref()
            .map(str::trim)
            .unwrap_or(current.name.as_str());
        if name.len() < 2 {
            return Err(AppError::BadRequest(
                "Nama gudang minimal 2 karakter.".to_string(),
            ));
        }
        let address = dto
            .address
            .as_deref()
            .map(str::trim)
            .unwrap_or(current.address.as_str());

        let updated = WarehouseRepo::update(
            &mut tx,
            warehouse_id,
            name,
            address,
            dto.is_active.unwrap_or(current.is_active),
        )
        .await?;

        AuditRepo::record(
            &mut tx,
            Some(auth_user.user_id),
            "warehouse",
            Some(updated.id),
            "warehouse.updated",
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
        warehouse_id: Uuid,
    ) -> Result<(), AppError> {
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;
        let current = WarehouseRepo::lock_for_update(&mut tx, warehouse_id).await?;
        if WarehouseRepo::has_positive_stock_or_movements(&mut tx, warehouse_id).await? {
            return Err(AppError::Conflict(
                "Gudang masih memiliki stok atau riwayat mutasi stok.".to_string(),
            ));
        }

        WarehouseRepo::delete(&mut tx, warehouse_id).await?;
        AuditRepo::record(
            &mut tx,
            Some(auth_user.user_id),
            "warehouse",
            Some(warehouse_id),
            "warehouse.deleted",
            auth_user.request_id.as_deref(),
            json!({ "code": current.code }),
        )
        .await?;

        tx.commit().await?;
        Ok(())
    }

    pub async fn list_stocks(
        state: &AppState,
        tenant_id: Uuid,
        warehouse_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<WarehouseStockItem>, i64), AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        WarehouseRepo::find_by_id(&mut tx, warehouse_id).await?;
        let res = WarehouseRepo::list_stocks(&mut tx, warehouse_id, limit, offset).await?;
        tx.commit().await?;
        Ok(res)
    }
}
