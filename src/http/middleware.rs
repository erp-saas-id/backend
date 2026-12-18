use crate::{config::AppConfig, error::ErrorEnvelope};
use axum::{
    body::Body,
    extract::Request,
    http::{HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::Response,
};
use chrono::Utc;
use std::time::Duration;
use tower_http::{
    cors::{AllowOrigin, CorsLayer},
    request_id::{MakeRequestId, RequestId},
    set_header::SetResponseHeaderLayer,
    timeout::TimeoutLayer,
};
use uuid::Uuid;

pub static X_REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");

#[derive(Clone, Default)]
pub struct UuidV7RequestId;

impl MakeRequestId for UuidV7RequestId {
    fn make_request_id<B>(&mut self, request: &Request<B>) -> Option<RequestId> {
        if let Some(existing) = request
            .headers()
            .get(&X_REQUEST_ID)
            .and_then(|v| v.to_str().ok())
            .filter(|s| Uuid::parse_str(s.trim()).is_ok())
            && let Ok(val) = HeaderValue::from_str(existing.trim())
        {
            return Some(RequestId::new(val));
        }

        let generated = Uuid::now_v7().to_string();
        HeaderValue::from_str(&generated).ok().map(RequestId::new)
    }
}

pub fn cors_layer(config: &AppConfig) -> CorsLayer {
    let scheme = config.cors_allowed_scheme.clone();
    let base_domain = config.base_domain.clone();
    let x_tenant_slug = HeaderName::from_static("x-tenant-slug");

    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin, _| {
            origin
                .to_str()
                .ok()
                .is_some_and(|raw| is_allowed_origin(raw, &scheme, &base_domain))
        }))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers([
            header::CONTENT_TYPE,
            header::AUTHORIZATION,
            X_REQUEST_ID.clone(),
            x_tenant_slug.clone(),
        ])
        .expose_headers([X_REQUEST_ID.clone()])
        .allow_credentials(true)
        .max_age(Duration::from_secs(3600))
}

pub fn is_allowed_origin(origin: &str, allowed_scheme: &str, base_domain: &str) -> bool {
    let Some((scheme, rest)) = origin.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case(allowed_scheme) || rest.contains('/') {
        return false;
    }

    let host = strip_port(rest).to_ascii_lowercase();
    if host == base_domain || host == "localhost" || host == "127.0.0.1" {
        return true;
    }
    if let Some(sub) = host.strip_suffix(".localhost") {
        return is_single_subdomain_label(sub);
    }
    if base_domain != "localhost"
        && let Some(sub) = host
            .strip_suffix(base_domain)
            .and_then(|prefix| prefix.strip_suffix('.'))
    {
        return is_single_subdomain_label(sub);
    }
    false
}

fn is_single_subdomain_label(label: &str) -> bool {
    !label.is_empty()
        && !label.contains('.')
        && label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn strip_port(authority: &str) -> &str {
    let trimmed = authority.trim();
    if let Some(after_open) = trimmed.strip_prefix('[')
        && let Some((host, _)) = after_open.split_once(']')
    {
        return host;
    }
    trimmed.split(':').next().unwrap_or(trimmed)
}

pub fn nosniff_header() -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::overriding(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    )
}

pub fn frame_options_header() -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::overriding(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"))
}

pub fn referrer_policy_header() -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::overriding(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    )
}

#[allow(deprecated)]
pub fn timeout_layer() -> TimeoutLayer {
    TimeoutLayer::new(Duration::from_secs(30))
}

pub async fn error_envelope_middleware(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let res = next.run(req).await;
    if !res.status().is_client_error() && !res.status().is_server_error() {
        return res;
    }

    let (mut parts, body) = res.into_parts();
    let bytes = axum::body::to_bytes(body, 1024 * 1024)
        .await
        .unwrap_or_default();

    let envelope = match serde_json::from_slice::<ErrorEnvelope>(&bytes) {
        Ok(mut parsed) if !parsed.success => {
            if parsed.path.is_empty() {
                parsed.path = path;
            }
            parsed
        }
        _ => ErrorEnvelope {
            success: false,
            message: default_status_message(parts.status),
            errors: None,
            timestamp: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            path,
        },
    };

    let body_bytes = serde_json::to_vec(&envelope).unwrap_or_default();
    parts.headers.remove(header::CONTENT_LENGTH);
    parts.headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    Response::from_parts(parts, Body::from(body_bytes))
}

fn default_status_message(status: StatusCode) -> String {
    match status {
        StatusCode::BAD_REQUEST => "Bad request".to_string(),
        StatusCode::UNAUTHORIZED => "Unauthorized".to_string(),
        StatusCode::FORBIDDEN => "Forbidden".to_string(),
        StatusCode::NOT_FOUND => "Resource not found".to_string(),
        StatusCode::METHOD_NOT_ALLOWED => "Method not allowed".to_string(),
        StatusCode::REQUEST_TIMEOUT => "Request timeout".to_string(),
        StatusCode::CONFLICT => "Conflict".to_string(),
        StatusCode::UNPROCESSABLE_ENTITY => "Validation failed".to_string(),
        _ => "Internal server error".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cors_allows_subdomains_and_rejects_foreign_origins() {
        assert!(is_allowed_origin(
            "http://acme.localhost:23000",
            "http",
            "localhost"
        ));
        assert!(is_allowed_origin(
            "http://localhost:23000",
            "http",
            "localhost"
        ));
        assert!(is_allowed_origin("https://acme.erp.id", "https", "erp.id"));
        assert!(!is_allowed_origin("https://evil.com", "https", "erp.id"));
        assert!(!is_allowed_origin(
            "http://a.b.localhost",
            "http",
            "localhost"
        ));
    }
}
