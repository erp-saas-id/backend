use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;
use validator::{Validate, ValidationError};

pub fn validate_tenant_slug(slug: &str) -> Result<(), ValidationError> {
    let trimmed = slug.trim();
    let valid_chars = trimmed
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    let valid = (2..=63).contains(&trimmed.len())
        && valid_chars
        && !trimmed.starts_with('-')
        && !trimmed.ends_with('-')
        && !matches!(trimmed, "www" | "api" | "localhost");

    if !valid {
        let mut err = ValidationError::new("invalid_slug");
        err.message = Some(
            "tenantSlug must be 2-63 lowercase letters, numbers, or hyphens and cannot be reserved"
                .into(),
        );
        return Err(err);
    }
    Ok(())
}

#[derive(Debug, Deserialize, Validate)]
#[serde(rename_all = "camelCase")]
pub struct RegisterTenantDto {
    #[validate(length(
        min = 2,
        max = 120,
        message = "tenantName must be between 2 and 120 characters"
    ))]
    pub tenant_name: String,
    #[validate(custom(function = "validate_tenant_slug"))]
    pub tenant_slug: String,
    #[validate(length(
        min = 2,
        max = 120,
        message = "adminName must be between 2 and 120 characters"
    ))]
    pub admin_name: String,
    #[validate(
        email(message = "adminEmail must be a valid email"),
        length(max = 254, message = "adminEmail must be at most 254 characters")
    )]
    pub admin_email: String,
    #[validate(length(
        min = 8,
        max = 128,
        message = "adminPassword must be between 8 and 128 characters"
    ))]
    pub admin_password: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterTenantResult {
    pub tenant_id: Uuid,
    pub slug: String,
    pub name: String,
    pub owner_user_id: Uuid,
}

#[derive(Debug, Deserialize, Validate)]
#[serde(rename_all = "camelCase")]
pub struct LoginDto {
    #[validate(email(message = "email must be a valid email"))]
    pub email: String,
    #[validate(length(min = 1, max = 128, message = "password must not be empty"))]
    pub password: String,
}

#[derive(Debug, FromRow)]
pub struct LoginUserRecord {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub password_hash: String,
    pub is_active: bool,
}

#[derive(Debug, FromRow)]
pub struct UserProfileRow {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthUserSummary {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub roles: Vec<String>,
    pub permissions: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginResponseData {
    pub user: AuthUserSummary,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeResponseData {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub is_active: bool,
    pub tenant_id: Uuid,
    pub tenant_slug: String,
    pub roles: Vec<String>,
    pub permissions: Vec<String>,
}
