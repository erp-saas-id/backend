use crate::{cache::CachedTenant, error::AppError, http::middleware::strip_port, state::AppState};
use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts},
};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct TenantContext {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub is_active: bool,
}

#[derive(Debug, FromRow)]
struct TenantRow {
    id: Uuid,
    name: String,
    slug: String,
    is_active: bool,
}

impl FromRequestParts<AppState> for TenantContext {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if let Some(existing) = parts.extensions.get::<TenantContext>() {
            return Ok(existing.clone());
        }

        let host = parts
            .headers
            .get(header::HOST)
            .and_then(|v| v.to_str().ok());
        let header_slug = parts
            .headers
            .get("x-tenant-slug")
            .and_then(|v| v.to_str().ok());

        let slug = extract_tenant_slug_from_headers(
            host,
            header_slug,
            &state.config.base_domain,
            state.config.trust_tenant_header,
        )?;

        let tenant = resolve_tenant_by_slug(state, &slug).await?;
        parts.extensions.insert(tenant.clone());
        Ok(tenant)
    }
}

pub async fn resolve_tenant_by_slug(
    state: &AppState,
    slug: &str,
) -> Result<TenantContext, AppError> {
    if let Some(cached) = state.redis.get_tenant_by_slug(slug).await? {
        return ensure_active_tenant(TenantContext {
            id: cached.id,
            name: cached.name,
            slug: cached.slug,
            is_active: cached.is_active,
        });
    }

    let row: Option<TenantRow> =
        sqlx::query_as("SELECT id, name, slug, is_active FROM tenants WHERE slug = $1")
            .bind(slug)
            .fetch_optional(&state.db)
            .await?;

    let tenant = row.ok_or_else(|| {
        AppError::NotFound(format!("Tenant dengan slug '{slug}' tidak ditemukan."))
    })?;

    let cached = CachedTenant {
        id: tenant.id,
        name: tenant.name.clone(),
        slug: tenant.slug.clone(),
        is_active: tenant.is_active,
    };
    state.redis.set_tenant_by_slug(&cached).await?;

    ensure_active_tenant(TenantContext {
        id: tenant.id,
        name: tenant.name,
        slug: tenant.slug,
        is_active: tenant.is_active,
    })
}

fn ensure_active_tenant(ctx: TenantContext) -> Result<TenantContext, AppError> {
    if !ctx.is_active {
        return Err(AppError::Forbidden(
            "Tenant berstatus nonaktif.".to_string(),
        ));
    }
    Ok(ctx)
}

pub fn extract_tenant_slug_from_headers(
    host_header: Option<&str>,
    header_slug: Option<&str>,
    base_domain: &str,
    trust_tenant_header: bool,
) -> Result<String, AppError> {
    let host_slug = host_header
        .map(strip_port)
        .map(str::to_ascii_lowercase)
        .and_then(|host| parse_subdomain_slug(&host, base_domain));

    let explicit_slug = header_slug
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);

    match (host_slug, explicit_slug) {
        (Some(sub), Some(hdr)) => {
            if sub != hdr {
                return Err(AppError::BadRequest(
                    "Konflik identitas tenant antara subdomain dan header X-Tenant-Slug."
                        .to_string(),
                ));
            }
            validate_slug(&sub)?;
            Ok(sub)
        }
        (Some(sub), None) => {
            validate_slug(&sub)?;
            Ok(sub)
        }
        (None, Some(hdr)) => {
            if !trust_tenant_header {
                return Err(AppError::BadRequest(
                    "Header X-Tenant-Slug tidak diizinkan pada lingkungan ini.".to_string(),
                ));
            }
            validate_slug(&hdr)?;
            Ok(hdr)
        }
        (None, None) => Err(AppError::BadRequest(
            "Konteks tenant tidak ditemukan pada subdomain atau header.".to_string(),
        )),
    }
}

fn parse_subdomain_slug(host: &str, base_domain: &str) -> Option<String> {
    if host.is_empty()
        || host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host == base_domain
    {
        return None;
    }

    let candidate = if let Some(sub) = host.strip_suffix(".localhost") {
        Some(sub)
    } else if base_domain != "localhost" {
        host.strip_suffix(base_domain)
            .and_then(|prefix| prefix.strip_suffix('.'))
    } else {
        None
    }?;

    if candidate.is_empty()
        || candidate.contains('.')
        || matches!(candidate, "www" | "api" | "localhost")
    {
        return None;
    }
    Some(candidate.to_string())
}

fn validate_slug(slug: &str) -> Result<(), AppError> {
    let valid = !slug.is_empty()
        && slug.len() <= 63
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && !matches!(slug, "www" | "api" | "localhost")
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');

    if !valid {
        return Err(AppError::BadRequest(
            "Format slug tenant tidak valid.".to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn resolves_host_with_port_and_handles_header_rules() {
        let s1 =
            extract_tenant_slug_from_headers(Some("acme.localhost:28080"), None, "localhost", true)
                .unwrap();
        assert_eq!(s1, "acme");

        let s2 = extract_tenant_slug_from_headers(
            Some("127.0.0.1:28080"),
            Some("beta-corp"),
            "localhost",
            true,
        )
        .unwrap();
        assert_eq!(s2, "beta-corp");

        let conflict = extract_tenant_slug_from_headers(
            Some("acme.localhost:28080"),
            Some("beta"),
            "localhost",
            true,
        );
        assert!(matches!(conflict, Err(AppError::BadRequest(_))));

        let untrusted = extract_tenant_slug_from_headers(
            Some("localhost:28080"),
            Some("acme"),
            "localhost",
            false,
        );
        assert!(matches!(untrusted, Err(AppError::BadRequest(_))));
    }
}
