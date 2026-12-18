use crate::{
    db::TenantTx,
    error::AppError,
    modules::inventory::product::dto::{ProductItem, ProductQuery},
};
use uuid::Uuid;

pub struct ProductRepo;

impl ProductRepo {
    pub async fn list(
        tx: &mut TenantTx<'_>,
        query: &ProductQuery,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<ProductItem>, i64), AppError> {
        let search_pattern = query
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{s}%"));

        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM products \
             WHERE ($1::text IS NULL OR sku ILIKE $1 OR name ILIKE $1) \
               AND ($2::boolean IS NULL OR is_active = $2)",
        )
        .bind(search_pattern.as_deref())
        .bind(query.is_active)
        .fetch_one(tx.conn())
        .await?;

        let items: Vec<ProductItem> = sqlx::query_as(
            "SELECT id, sku, name, description, purchase_price, selling_price, min_stock, \
                    is_active, created_at, updated_at \
             FROM products \
             WHERE ($1::text IS NULL OR sku ILIKE $1 OR name ILIKE $1) \
               AND ($2::boolean IS NULL OR is_active = $2) \
             ORDER BY created_at DESC LIMIT $3 OFFSET $4",
        )
        .bind(search_pattern.as_deref())
        .bind(query.is_active)
        .bind(limit)
        .bind(offset)
        .fetch_all(tx.conn())
        .await?;

        Ok((items, total))
    }

    pub async fn find_by_id(
        tx: &mut TenantTx<'_>,
        product_id: Uuid,
    ) -> Result<ProductItem, AppError> {
        let row: Option<ProductItem> = sqlx::query_as(
            "SELECT id, sku, name, description, purchase_price, selling_price, min_stock, \
                    is_active, created_at, updated_at \
             FROM products WHERE id = $1",
        )
        .bind(product_id)
        .fetch_optional(tx.conn())
        .await?;

        row.ok_or_else(|| AppError::NotFound("Produk tidak ditemukan.".to_string()))
    }

    pub async fn lock_for_update(
        tx: &mut TenantTx<'_>,
        product_id: Uuid,
    ) -> Result<ProductItem, AppError> {
        let row: Option<ProductItem> = sqlx::query_as(
            "SELECT id, sku, name, description, purchase_price, selling_price, min_stock, \
                    is_active, created_at, updated_at \
             FROM products WHERE id = $1 FOR UPDATE",
        )
        .bind(product_id)
        .fetch_optional(tx.conn())
        .await?;

        row.ok_or_else(|| AppError::NotFound("Produk tidak ditemukan.".to_string()))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create(
        tx: &mut TenantTx<'_>,
        product_id: Uuid,
        sku: &str,
        name: &str,
        description: &str,
        purchase_price: i64,
        selling_price: i64,
        min_stock: i32,
    ) -> Result<ProductItem, AppError> {
        let tenant_id = tx.tenant_id();
        let item: ProductItem = sqlx::query_as(
            "INSERT INTO products (id, tenant_id, sku, name, description, purchase_price, selling_price, min_stock, is_active) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, true) \
             RETURNING id, sku, name, description, purchase_price, selling_price, min_stock, is_active, created_at, updated_at",
        )
        .bind(product_id)
        .bind(tenant_id)
        .bind(sku)
        .bind(name)
        .bind(description)
        .bind(purchase_price)
        .bind(selling_price)
        .bind(min_stock)
        .fetch_one(tx.conn())
        .await?;

        Ok(item)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn update(
        tx: &mut TenantTx<'_>,
        product_id: Uuid,
        name: &str,
        description: &str,
        purchase_price: i64,
        selling_price: i64,
        min_stock: i32,
        is_active: bool,
    ) -> Result<ProductItem, AppError> {
        let item: ProductItem = sqlx::query_as(
            "UPDATE products \
             SET name = $1, description = $2, purchase_price = $3, selling_price = $4, \
                 min_stock = $5, is_active = $6, updated_at = now() \
             WHERE id = $7 \
             RETURNING id, sku, name, description, purchase_price, selling_price, min_stock, is_active, created_at, updated_at",
        )
        .bind(name)
        .bind(description)
        .bind(purchase_price)
        .bind(selling_price)
        .bind(min_stock)
        .bind(is_active)
        .bind(product_id)
        .fetch_one(tx.conn())
        .await?;

        Ok(item)
    }

    pub async fn has_positive_stock_or_movements(
        tx: &mut TenantTx<'_>,
        product_id: Uuid,
    ) -> Result<bool, AppError> {
        let has_stock: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM warehouse_stocks WHERE product_id = $1 AND quantity > 0)",
        )
        .bind(product_id)
        .fetch_one(tx.conn())
        .await?;
        if has_stock {
            return Ok(true);
        }

        let has_movements: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM stock_movements WHERE product_id = $1)",
        )
        .bind(product_id)
        .fetch_one(tx.conn())
        .await?;
        Ok(has_movements)
    }

    pub async fn delete(tx: &mut TenantTx<'_>, product_id: Uuid) -> Result<(), AppError> {
        sqlx::query("DELETE FROM products WHERE id = $1")
            .bind(product_id)
            .execute(tx.conn())
            .await?;
        Ok(())
    }
}
