use crate::{
    db::TenantTx,
    error::AppError,
    modules::inventory::warehouse::dto::{WarehouseItem, WarehouseStockItem},
};
use uuid::Uuid;

pub struct WarehouseRepo;

impl WarehouseRepo {
    pub async fn list(
        tx: &mut TenantTx<'_>,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<WarehouseItem>, i64), AppError> {
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM warehouses")
            .fetch_one(tx.conn())
            .await?;

        let items: Vec<WarehouseItem> = sqlx::query_as(
            "SELECT id, code, name, address, is_active, created_at, updated_at \
             FROM warehouses ORDER BY created_at DESC LIMIT $1 OFFSET $2",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(tx.conn())
        .await?;

        Ok((items, total))
    }

    pub async fn find_by_id(
        tx: &mut TenantTx<'_>,
        warehouse_id: Uuid,
    ) -> Result<WarehouseItem, AppError> {
        let row: Option<WarehouseItem> = sqlx::query_as(
            "SELECT id, code, name, address, is_active, created_at, updated_at \
             FROM warehouses WHERE id = $1",
        )
        .bind(warehouse_id)
        .fetch_optional(tx.conn())
        .await?;

        row.ok_or_else(|| AppError::NotFound("Gudang tidak ditemukan.".to_string()))
    }

    pub async fn lock_for_update(
        tx: &mut TenantTx<'_>,
        warehouse_id: Uuid,
    ) -> Result<WarehouseItem, AppError> {
        let row: Option<WarehouseItem> = sqlx::query_as(
            "SELECT id, code, name, address, is_active, created_at, updated_at \
             FROM warehouses WHERE id = $1 FOR UPDATE",
        )
        .bind(warehouse_id)
        .fetch_optional(tx.conn())
        .await?;

        row.ok_or_else(|| AppError::NotFound("Gudang tidak ditemukan.".to_string()))
    }

    pub async fn create(
        tx: &mut TenantTx<'_>,
        warehouse_id: Uuid,
        code: &str,
        name: &str,
        address: &str,
    ) -> Result<WarehouseItem, AppError> {
        let tenant_id = tx.tenant_id();
        let item: WarehouseItem = sqlx::query_as(
            "INSERT INTO warehouses (id, tenant_id, code, name, address, is_active) \
             VALUES ($1, $2, $3, $4, $5, true) \
             RETURNING id, code, name, address, is_active, created_at, updated_at",
        )
        .bind(warehouse_id)
        .bind(tenant_id)
        .bind(code)
        .bind(name)
        .bind(address)
        .fetch_one(tx.conn())
        .await?;

        Ok(item)
    }

    pub async fn update(
        tx: &mut TenantTx<'_>,
        warehouse_id: Uuid,
        name: &str,
        address: &str,
        is_active: bool,
    ) -> Result<WarehouseItem, AppError> {
        let item: WarehouseItem = sqlx::query_as(
            "UPDATE warehouses SET name = $1, address = $2, is_active = $3, updated_at = now() \
             WHERE id = $4 \
             RETURNING id, code, name, address, is_active, created_at, updated_at",
        )
        .bind(name)
        .bind(address)
        .bind(is_active)
        .bind(warehouse_id)
        .fetch_one(tx.conn())
        .await?;

        Ok(item)
    }

    pub async fn has_positive_stock_or_movements(
        tx: &mut TenantTx<'_>,
        warehouse_id: Uuid,
    ) -> Result<bool, AppError> {
        let has_stock: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM warehouse_stocks WHERE warehouse_id = $1 AND quantity > 0)",
        )
        .bind(warehouse_id)
        .fetch_one(tx.conn())
        .await?;
        if has_stock {
            return Ok(true);
        }

        let has_movements: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM stock_movements \
             WHERE source_warehouse_id = $1 OR target_warehouse_id = $1)",
        )
        .bind(warehouse_id)
        .fetch_one(tx.conn())
        .await?;
        Ok(has_movements)
    }

    pub async fn delete(tx: &mut TenantTx<'_>, warehouse_id: Uuid) -> Result<(), AppError> {
        sqlx::query("DELETE FROM warehouses WHERE id = $1")
            .bind(warehouse_id)
            .execute(tx.conn())
            .await?;
        Ok(())
    }

    pub async fn list_stocks(
        tx: &mut TenantTx<'_>,
        warehouse_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<WarehouseStockItem>, i64), AppError> {
        let total: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM warehouse_stocks WHERE warehouse_id = $1")
                .bind(warehouse_id)
                .fetch_one(tx.conn())
                .await?;

        let items: Vec<WarehouseStockItem> = sqlx::query_as(
            "SELECT ws.product_id, p.sku, p.name AS product_name, ws.quantity, p.min_stock, \
                    (ws.quantity <= p.min_stock) AS is_low_stock, ws.updated_at \
             FROM warehouse_stocks ws \
             INNER JOIN products p ON p.id = ws.product_id \
             WHERE ws.warehouse_id = $1 \
             ORDER BY p.sku ASC LIMIT $2 OFFSET $3",
        )
        .bind(warehouse_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(tx.conn())
        .await?;

        Ok((items, total))
    }
}
