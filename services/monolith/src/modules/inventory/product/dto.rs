use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;
use validator::Validate;

#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ProductItem {
    pub id: Uuid,
    pub sku: String,
    pub name: String,
    pub description: String,
    pub purchase_price: i64,
    pub selling_price: i64,
    pub min_stock: i32,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, Validate)]
#[serde(rename_all = "camelCase")]
pub struct ProductQuery {
    pub page: Option<i64>,
    pub limit: Option<i64>,
    pub search: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize, Validate)]
#[serde(rename_all = "camelCase")]
pub struct CreateProductDto {
    #[validate(length(min = 1, max = 50, message = "sku must be between 1 and 50 characters"))]
    pub sku: String,
    #[validate(length(
        min = 2,
        max = 120,
        message = "name must be between 2 and 120 characters"
    ))]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[validate(range(min = 0, message = "purchasePrice must be at least 0"))]
    pub purchase_price: i64,
    #[validate(range(min = 0, message = "sellingPrice must be at least 0"))]
    pub selling_price: i64,
    #[serde(default)]
    #[validate(range(min = 0, message = "minStock must be at least 0"))]
    pub min_stock: i32,
}

#[derive(Debug, Deserialize, Validate)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProductDto {
    #[validate(length(
        min = 2,
        max = 120,
        message = "name must be between 2 and 120 characters"
    ))]
    pub name: Option<String>,
    pub description: Option<String>,
    #[validate(range(min = 0, message = "purchasePrice must be at least 0"))]
    pub purchase_price: Option<i64>,
    #[validate(range(min = 0, message = "sellingPrice must be at least 0"))]
    pub selling_price: Option<i64>,
    #[validate(range(min = 0, message = "minStock must be at least 0"))]
    pub min_stock: Option<i32>,
    pub is_active: Option<bool>,
}
