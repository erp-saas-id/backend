use crate::{
    error::AppError,
    http::TenantContext,
    modules::{auth::token::verify_access_token, rbac::repo::RbacRepo},
    state::AppState,
};
use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts},
};
use axum_extra::extract::CookieJar;
use std::collections::HashSet;
use uuid::Uuid;

pub const ACCESS_COOKIE_NAME: &str = "access_token";
pub const REFRESH_COOKIE_NAME: &str = "refresh_token";

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: Uuid,
    pub tenant_id: Uuid,
    pub tenant_slug: String,
    pub request_id: Option<String>,
    pub roles: Vec<String>,
    pub permissions: HashSet<String>,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let tenant = TenantContext::from_request_parts(parts, state).await?;
        let token = extract_access_token(parts, state).await?;
        let claims = verify_access_token(&token, &state.config)?;

        if claims.tenant_id != tenant.id {
            return Err(AppError::Unauthorized(
                "Token tidak berlaku untuk konteks tenant ini.".to_string(),
            ));
        }

        let auth_data = load_or_cache_user_auth(state, tenant.id, claims.sub).await?;
        if !auth_data.is_active {
            return Err(AppError::Unauthorized(
                "Akun pengguna berstatus nonaktif.".to_string(),
            ));
        }

        let request_id = parts
            .headers
            .get("x-request-id")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        Ok(Self {
            user_id: claims.sub,
            tenant_id: tenant.id,
            tenant_slug: tenant.slug,
            request_id,
            roles: auth_data.roles,
            permissions: auth_data.permissions,
        })
    }
}

async fn extract_access_token(parts: &mut Parts, state: &AppState) -> Result<String, AppError> {
    if let Ok(jar) = CookieJar::from_request_parts(parts, state).await
        && let Some(cookie) = jar.get(ACCESS_COOKIE_NAME)
        && !cookie.value().trim().is_empty()
    {
        return Ok(cookie.value().to_string());
    }

    if let Some(auth_hdr) = parts
        .headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        && let Some(bearer) = auth_hdr
            .strip_prefix("Bearer ")
            .or_else(|| auth_hdr.strip_prefix("bearer "))
        && !bearer.trim().is_empty()
    {
        return Ok(bearer.trim().to_string());
    }

    Err(AppError::Unauthorized(
        "Token akses tidak ditemukan.".to_string(),
    ))
}

async fn load_or_cache_user_auth(
    state: &AppState,
    tenant_id: Uuid,
    user_id: Uuid,
) -> Result<crate::cache::CachedUserAuth, AppError> {
    if let Some(cached) = state.redis.get_user_auth(tenant_id, user_id).await? {
        return Ok(cached);
    }

    let loaded = RbacRepo::load_user_auth_for_cache(&state.db, tenant_id, user_id).await?;
    let auth = loaded.ok_or_else(|| {
        AppError::Unauthorized("Sesi pengguna tidak ditemukan pada tenant ini.".to_string())
    })?;
    state.redis.set_user_auth(tenant_id, user_id, &auth).await?;
    Ok(auth)
}
