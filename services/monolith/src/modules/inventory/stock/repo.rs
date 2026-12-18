use crate::{
    db::TenantTx,
    error::AppError,
    modules::inventory::stock::dto::{StockMovementItem, StockMovementQuery},
};
use std::collections::BTreeMap;
use uuid::Uuid;

pub struct StockRepo;

impl StockRepo {
    pub async fn list(
        tx: &mut TenantTx<'_>,
        query: &StockMovementQuery,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<StockMovementItem>, i64), AppError> {
        let movement_type = query.movement_type.map(|m| m.as_str());

        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM stock_movements \
             WHERE deleted_at IS NULL \
               AND ($1::uuid IS NULL OR product_id = $1) \
               AND ($2::uuid IS NULL OR source_warehouse_id = $2 OR target_warehouse_id = $2) \
               AND ($3::text IS NULL OR movement_type = $3)",
        )
        .bind(query.product_id)
        .bind(query.warehouse_id)
        .bind(movement_type)
        .fetch_one(tx.conn())
        .await?;

        let items: Vec<StockMovementItem> = sqlx::query_as(
            "SELECT id, product_id, source_warehouse_id, target_warehouse_id, movement_type, \
                    quantity_delta, reference_type, reference_id, notes, created_by, created_at \
             FROM stock_movements \
             WHERE deleted_at IS NULL \
               AND ($1::uuid IS NULL OR product_id = $1) \
               AND ($2::uuid IS NULL OR source_warehouse_id = $2 OR target_warehouse_id = $2) \
               AND ($3::text IS NULL OR movement_type = $3) \
             ORDER BY created_at DESC LIMIT $4 OFFSET $5",
        )
        .bind(query.product_id)
        .bind(query.warehouse_id)
        .bind(movement_type)
        .bind(limit)
        .bind(offset)
        .fetch_all(tx.conn())
        .await?;

        Ok((items, total))
    }

    pub async fn lock_active_movement(
        tx: &mut TenantTx<'_>,
        movement_id: Uuid,
    ) -> Result<StockMovementItem, AppError> {
        let row: Option<StockMovementItem> = sqlx::query_as(
            "SELECT id, product_id, source_warehouse_id, target_warehouse_id, movement_type, \
                    quantity_delta, reference_type, reference_id, notes, created_by, created_at \
             FROM stock_movements WHERE id = $1 AND deleted_at IS NULL FOR UPDATE",
        )
        .bind(movement_id)
        .fetch_optional(tx.conn())
        .await?;

        row.ok_or_else(|| AppError::NotFound("Catatan mutasi stok tidak ditemukan.".to_string()))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn insert_movement(
        tx: &mut TenantTx<'_>,
        product_id: Uuid,
        source_warehouse_id: Option<Uuid>,
        target_warehouse_id: Option<Uuid>,
        movement_type: &str,
        quantity_delta: i32,
        reference_type: Option<&str>,
        reference_id: Option<Uuid>,
        notes: &str,
        created_by: Uuid,
    ) -> Result<StockMovementItem, AppError> {
        let tenant_id = tx.tenant_id();
        let item: StockMovementItem = sqlx::query_as(
            "INSERT INTO stock_movements (id, tenant_id, product_id, source_warehouse_id, target_warehouse_id, \
                 movement_type, quantity_delta, reference_type, reference_id, notes, created_by) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
             RETURNING id, product_id, source_warehouse_id, target_warehouse_id, movement_type, \
                       quantity_delta, reference_type, reference_id, notes, created_by, created_at",
        )
        .bind(Uuid::now_v7())
        .bind(tenant_id)
        .bind(product_id)
        .bind(source_warehouse_id)
        .bind(target_warehouse_id)
        .bind(movement_type)
        .bind(quantity_delta)
        .bind(reference_type)
        .bind(reference_id)
        .bind(notes)
        .bind(created_by)
        .fetch_one(tx.conn())
        .await?;

        Ok(item)
    }

    pub async fn soft_delete_movement(
        tx: &mut TenantTx<'_>,
        movement_id: Uuid,
    ) -> Result<(), AppError> {
        sqlx::query("UPDATE stock_movements SET deleted_at = now() WHERE id = $1")
            .bind(movement_id)
            .execute(tx.conn())
            .await?;
        Ok(())
    }

    pub async fn apply_stock_deltas(
        tx: &mut TenantTx<'_>,
        deltas: &[(Uuid, Uuid, i32)],
    ) -> Result<(), AppError> {
        let mut grouped: BTreeMap<(Uuid, Uuid), i32> = BTreeMap::new();
        for &(warehouse_id, product_id, delta) in deltas {
            let entry = grouped.entry((warehouse_id, product_id)).or_insert(0);
            *entry = entry.checked_add(delta).ok_or_else(|| {
                AppError::BadRequest("Jumlah perubahan stok melebihi batas.".to_string())
            })?;
        }

        let tenant_id = tx.tenant_id();
        let mut updates: Vec<(Uuid, Uuid, i32)> = Vec::with_capacity(grouped.len());

        for ((warehouse_id, product_id), delta) in grouped {
            sqlx::query(
                "INSERT INTO warehouse_stocks (id, tenant_id, warehouse_id, product_id, quantity) \
                 VALUES ($1, $2, $3, $4, 0) \
                 ON CONFLICT (tenant_id, warehouse_id, product_id) DO NOTHING",
            )
            .bind(Uuid::now_v7())
            .bind(tenant_id)
            .bind(warehouse_id)
            .bind(product_id)
            .execute(tx.conn())
            .await?;

            let current_qty: i32 = sqlx::query_scalar(
                "SELECT quantity FROM warehouse_stocks \
                 WHERE warehouse_id = $1 AND product_id = $2 FOR UPDATE",
            )
            .bind(warehouse_id)
            .bind(product_id)
            .fetch_one(tx.conn())
            .await?;

            let next_qty = current_qty.checked_add(delta).ok_or_else(|| {
                AppError::BadRequest("Perhitungan stok melebihi batas.".to_string())
            })?;
            if next_qty < 0 {
                return Err(AppError::Conflict(
                    "Stok gudang tidak mencukupi untuk operasi ini.".to_string(),
                ));
            }
            updates.push((warehouse_id, product_id, next_qty));
        }

        for (warehouse_id, product_id, next_qty) in updates {
            sqlx::query(
                "UPDATE warehouse_stocks SET quantity = $1, updated_at = now() \
                 WHERE warehouse_id = $2 AND product_id = $3",
            )
            .bind(next_qty)
            .bind(warehouse_id)
            .bind(product_id)
            .execute(tx.conn())
            .await?;
        }

        Ok(())
    }
}
