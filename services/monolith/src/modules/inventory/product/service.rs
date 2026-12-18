use crate::{
    db::TenantTx,
    error::AppError,
    http::AuthUser,
    modules::{
        audit::repo::AuditRepo,
        inventory::product::{
            dto::{CreateProductDto, ProductItem, ProductQuery, UpdateProductDto},
            repo::ProductRepo,
        },
    },
    state::AppState,
};
use serde_json::json;
use uuid::Uuid;

pub struct ProductService;

impl ProductService {
    pub async fn list(
        state: &AppState,
        tenant_id: Uuid,
        query: &ProductQuery,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<ProductItem>, i64), AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let res = ProductRepo::list(&mut tx, query, limit, offset).await?;
        tx.commit().await?;
        Ok(res)
    }

    pub async fn get(
        state: &AppState,
        tenant_id: Uuid,
        product_id: Uuid,
    ) -> Result<ProductItem, AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let item = ProductRepo::find_by_id(&mut tx, product_id).await?;
        tx.commit().await?;
        Ok(item)
    }

    pub async fn create(
        state: &AppState,
        auth_user: &AuthUser,
        dto: CreateProductDto,
    ) -> Result<ProductItem, AppError> {
        let sku = dto.sku.trim();
        let name = dto.name.trim();
        if sku.is_empty() || name.len() < 2 {
            return Err(AppError::BadRequest(
                "SKU tidak boleh kosong dan nama produk minimal 2 karakter.".to_string(),
            ));
        }

        let product_id = Uuid::now_v7();
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;
        let item = ProductRepo::create(
            &mut tx,
            product_id,
            sku,
            name,
            dto.description.trim(),
            dto.purchase_price,
            dto.selling_price,
            dto.min_stock,
        )
        .await?;

        AuditRepo::record(
            &mut tx,
            Some(auth_user.user_id),
            "product",
            Some(item.id),
            "product.created",
            auth_user.request_id.as_deref(),
            json!({ "sku": item.sku, "name": item.name }),
        )
        .await?;

        tx.commit().await?;
        Ok(item)
    }

    pub async fn update(
        state: &AppState,
        auth_user: &AuthUser,
        product_id: Uuid,
        dto: UpdateProductDto,
    ) -> Result<ProductItem, AppError> {
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;
        let current = ProductRepo::lock_for_update(&mut tx, product_id).await?;

        let name = dto
            .name
            .as_deref()
            .map(str::trim)
            .unwrap_or(current.name.as_str());
        if name.len() < 2 {
            return Err(AppError::BadRequest(
                "Nama produk minimal 2 karakter.".to_string(),
            ));
        }
        let description = dto
            .description
            .as_deref()
            .map(str::trim)
            .unwrap_or(current.description.as_str());

        let updated = ProductRepo::update(
            &mut tx,
            product_id,
            name,
            description,
            dto.purchase_price.unwrap_or(current.purchase_price),
            dto.selling_price.unwrap_or(current.selling_price),
            dto.min_stock.unwrap_or(current.min_stock),
            dto.is_active.unwrap_or(current.is_active),
        )
        .await?;

        AuditRepo::record(
            &mut tx,
            Some(auth_user.user_id),
            "product",
            Some(updated.id),
            "product.updated",
            auth_user.request_id.as_deref(),
            json!({ "sku": updated.sku }),
        )
        .await?;

        tx.commit().await?;
        Ok(updated)
    }

    pub async fn delete(
        state: &AppState,
        auth_user: &AuthUser,
        product_id: Uuid,
    ) -> Result<(), AppError> {
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;
        let current = ProductRepo::lock_for_update(&mut tx, product_id).await?;
        if ProductRepo::has_positive_stock_or_movements(&mut tx, product_id).await? {
            return Err(AppError::Conflict(
                "Produk masih memiliki stok atau riwayat mutasi stok.".to_string(),
            ));
        }

        ProductRepo::delete(&mut tx, product_id).await?;
        AuditRepo::record(
            &mut tx,
            Some(auth_user.user_id),
            "product",
            Some(product_id),
            "product.deleted",
            auth_user.request_id.as_deref(),
            json!({ "sku": current.sku }),
        )
        .await?;

        tx.commit().await?;
        Ok(())
    }
}
