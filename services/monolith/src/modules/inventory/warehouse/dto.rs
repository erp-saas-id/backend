use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;
use validator::Validate;

#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct WarehouseItem {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub address: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct WarehouseStockItem {
    pub product_id: Uuid,
    pub sku: String,
    pub product_name: String,
    pub quantity: i32,
    pub min_stock: i32,
    pub is_low_stock: bool,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, Validate)]
#[serde(rename_all = "camelCase")]
pub struct CreateWarehouseDto {
    #[validate(length(
        min = 1,
        max = 30,
        message = "code must be between 1 and 30 characters"
    ))]
    pub code: String,
    #[validate(length(
        min = 2,
        max = 120,
        message = "name must be between 2 and 120 characters"
    ))]
    pub name: String,
    #[serde(default)]
    pub address: String,
}

#[derive(Debug, Deserialize, Validate)]
#[serde(rename_all = "camelCase")]
pub struct UpdateWarehouseDto {
    #[validate(length(
        min = 2,
        max = 120,
        message = "name must be between 2 and 120 characters"
    ))]
    pub name: Option<String>,
    pub address: Option<String>,
    pub is_active: Option<bool>,
}
