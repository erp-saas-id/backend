use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;
use validator::Validate;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccountType {
    Asset,
    Liability,
    Equity,
    Revenue,
    Expense,
}

impl AccountType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Asset => "asset",
            Self::Liability => "liability",
            Self::Equity => "equity",
            Self::Revenue => "revenue",
            Self::Expense => "expense",
        }
    }
}

#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AccountItem {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub account_type: String,
    pub is_system: bool,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize, Validate)]
#[serde(rename_all = "camelCase")]
pub struct AccountQuery {
    pub page: Option<i64>,
    pub limit: Option<i64>,
    pub account_type: Option<AccountType>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize, Validate)]
#[serde(rename_all = "camelCase")]
pub struct CreateAccountDto {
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
    pub account_type: AccountType,
}

#[derive(Debug, Deserialize, Validate)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAccountDto {
    #[validate(length(
        min = 1,
        max = 30,
        message = "code must be between 1 and 30 characters"
    ))]
    pub code: Option<String>,
    #[validate(length(
        min = 2,
        max = 120,
        message = "name must be between 2 and 120 characters"
    ))]
    pub name: Option<String>,
    pub is_active: Option<bool>,
}
