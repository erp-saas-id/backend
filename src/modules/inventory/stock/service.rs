use crate::{
    db::TenantTx,
    error::AppError,
    http::AuthUser,
    modules::{
        audit::repo::AuditRepo,
        inventory::{
            product::repo::ProductRepo,
            stock::{
                dto::{
                    CreateStockMovementDto, MovementType, StockMovementItem, StockMovementQuery,
                },
                repo::StockRepo,
            },
            warehouse::repo::WarehouseRepo,
        },
    },
    state::AppState,
};
use serde_json::json;
use uuid::Uuid;

pub struct StockService;

impl StockService {
    pub async fn list(
        state: &AppState,
        tenant_id: Uuid,
        query: &StockMovementQuery,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<StockMovementItem>, i64), AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let res = StockRepo::list(&mut tx, query, limit, offset).await?;
        tx.commit().await?;
        Ok(res)
    }

    pub async fn create(
        state: &AppState,
        auth_user: &AuthUser,
        dto: CreateStockMovementDto,
    ) -> Result<StockMovementItem, AppError> {
        let deltas = validate_and_build_deltas(&dto)?;
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;

        let product = ProductRepo::find_by_id(&mut tx, dto.product_id).await?;
        if !product.is_active {
            return Err(AppError::Conflict("Produk berstatus nonaktif.".to_string()));
        }

        ensure_active_warehouses(&mut tx, dto.source_warehouse_id, dto.target_warehouse_id).await?;
        StockRepo::apply_stock_deltas(&mut tx, &deltas).await?;

        let item = StockRepo::insert_movement(
            &mut tx,
            dto.product_id,
            dto.source_warehouse_id,
            dto.target_warehouse_id,
            dto.movement_type.as_str(),
            dto.quantity_delta,
            None,
            None,
            dto.notes.trim(),
            auth_user.user_id,
        )
        .await?;

        AuditRepo::record(
            &mut tx,
            Some(auth_user.user_id),
            "stock_movement",
            Some(item.id),
            &format!("stock.{}", dto.movement_type.as_str()),
            auth_user.request_id.as_deref(),
            json!({
                "productId": item.product_id,
                "movementType": item.movement_type,
                "quantityDelta": item.quantity_delta
            }),
        )
        .await?;

        tx.commit().await?;
        Ok(item)
    }

    pub async fn soft_delete_manual(
        state: &AppState,
        auth_user: &AuthUser,
        movement_id: Uuid,
    ) -> Result<(), AppError> {
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;
        let current = StockRepo::lock_active_movement(&mut tx, movement_id).await?;

        if current.reference_type.is_some() {
            return Err(AppError::Conflict(
                "Mutasi stok terikat dokumen transaksi tidak dapat dihapus manual.".to_string(),
            ));
        }

        let inverse = build_inverse_deltas(&current)?;
        StockRepo::apply_stock_deltas(&mut tx, &inverse).await?;
        StockRepo::soft_delete_movement(&mut tx, movement_id).await?;

        AuditRepo::record(
            &mut tx,
            Some(auth_user.user_id),
            "stock_movement",
            Some(movement_id),
            "stock.movement.deleted",
            auth_user.request_id.as_deref(),
            json!({ "productId": current.product_id, "movementType": current.movement_type }),
        )
        .await?;

        tx.commit().await?;
        Ok(())
    }
}

async fn ensure_active_warehouses(
    tx: &mut TenantTx<'_>,
    source_id: Option<Uuid>,
    target_id: Option<Uuid>,
) -> Result<(), AppError> {
    let mut ids: Vec<Uuid> = [source_id, target_id].into_iter().flatten().collect();
    ids.sort_unstable();
    ids.dedup();
    for wid in ids {
        let wh = WarehouseRepo::find_by_id(tx, wid).await?;
        if !wh.is_active {
            return Err(AppError::Conflict("Gudang berstatus nonaktif.".to_string()));
        }
    }
    Ok(())
}

fn validate_and_build_deltas(
    dto: &CreateStockMovementDto,
) -> Result<Vec<(Uuid, Uuid, i32)>, AppError> {
    match dto.movement_type {
        MovementType::In => match (dto.source_warehouse_id, dto.target_warehouse_id) {
            (None, Some(target)) if dto.quantity_delta > 0 => {
                Ok(vec![(target, dto.product_id, dto.quantity_delta)])
            }
            _ => Err(AppError::BadRequest(
                "Mutasi masuk wajib mengisi targetWarehouseId, mengosongkan sourceWarehouseId, dan quantityDelta > 0.".to_string(),
            )),
        },
        MovementType::Out => match (dto.source_warehouse_id, dto.target_warehouse_id) {
            (Some(source), None) if dto.quantity_delta > 0 => {
                Ok(vec![(source, dto.product_id, -dto.quantity_delta)])
            }
            _ => Err(AppError::BadRequest(
                "Mutasi keluar wajib mengisi sourceWarehouseId, mengosongkan targetWarehouseId, dan quantityDelta > 0.".to_string(),
            )),
        },
        MovementType::Transfer => match (dto.source_warehouse_id, dto.target_warehouse_id) {
            (Some(source), Some(target)) if source != target && dto.quantity_delta > 0 => {
                Ok(vec![
                    (source, dto.product_id, -dto.quantity_delta),
                    (target, dto.product_id, dto.quantity_delta),
                ])
            }
            _ => Err(AppError::BadRequest(
                "Mutasi transfer wajib mengisi sourceWarehouseId dan targetWarehouseId berbeda serta quantityDelta > 0.".to_string(),
            )),
        },
        MovementType::Adjust => match (dto.source_warehouse_id, dto.target_warehouse_id) {
            (None, Some(target)) if dto.quantity_delta != 0 => {
                Ok(vec![(target, dto.product_id, dto.quantity_delta)])
            }
            _ => Err(AppError::BadRequest(
                "Mutasi penyesuaian wajib mengisi targetWarehouseId, mengosongkan sourceWarehouseId, dan quantityDelta != 0.".to_string(),
            )),
        },
    }
}

fn build_inverse_deltas(item: &StockMovementItem) -> Result<Vec<(Uuid, Uuid, i32)>, AppError> {
    match item.movement_type.as_str() {
        "in" | "adjust" => {
            let target = item.target_warehouse_id.ok_or_else(|| {
                AppError::Internal("invalid stock movement missing target".to_string())
            })?;
            let inv = item
                .quantity_delta
                .checked_neg()
                .ok_or_else(|| AppError::BadRequest("Nilai mutasi tidak dapat dibalik.".into()))?;
            Ok(vec![(target, item.product_id, inv)])
        }
        "out" => {
            let source = item.source_warehouse_id.ok_or_else(|| {
                AppError::Internal("invalid stock movement missing source".to_string())
            })?;
            Ok(vec![(source, item.product_id, item.quantity_delta)])
        }
        "transfer" => {
            let source = item
                .source_warehouse_id
                .ok_or_else(|| AppError::Internal("invalid transfer missing source".to_string()))?;
            let target = item
                .target_warehouse_id
                .ok_or_else(|| AppError::Internal("invalid transfer missing target".to_string()))?;
            Ok(vec![
                (source, item.product_id, item.quantity_delta),
                (target, item.product_id, -item.quantity_delta),
            ])
        }
        other => Err(AppError::Internal(format!(
            "unknown movement type: {other}"
        ))),
    }
}
