#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
    routing::get,
};
use common::{TestContext, send_request};
use erp_backend::{AppState, build_router_with_extra, http::TenantContext, response::ApiResponse};
use serde::Serialize;
use uuid::Uuid;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TenantEcho {
    id: Uuid,
    slug: String,
    name: String,
}

async fn echo_tenant_handler(tenant: TenantContext) -> impl axum::response::IntoResponse {
    ApiResponse::ok(TenantEcho {
        id: tenant.id,
        slug: tenant.slug,
        name: tenant.name,
    })
}

fn router_with_tenant_probe(state: AppState) -> Router {
    let probe = Router::new().route("/_probe/tenant", get(echo_tenant_handler));
    build_router_with_extra(state, Some(probe))
}

#[tokio::test]
async fn health_endpoint_and_security_headers_match_contract() {
    let ctx = TestContext::new().await;
    let client_req_id = Uuid::now_v7().to_string();

    let req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/health")
        .header("x-request-id", &client_req_id)
        .body(Body::empty())
        .unwrap();

    let (status, headers, body) = send_request(&ctx.router, req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["success"], true);
    assert_eq!(body["data"]["status"], "ok");
    assert_eq!(body["data"]["database"], "up");
    assert_eq!(body["data"]["redis"], "up");
    assert_eq!(
        headers.get("x-request-id").unwrap().to_str().unwrap(),
        client_req_id
    );
    assert_eq!(
        headers
            .get("x-content-type-options")
            .unwrap()
            .to_str()
            .unwrap(),
        "nosniff"
    );
    assert_eq!(
        headers.get("x-frame-options").unwrap().to_str().unwrap(),
        "DENY"
    );
}

#[tokio::test]
async fn not_found_returns_contract_error_envelope_with_path() {
    let ctx = TestContext::new().await;

    let req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/tidak-ada")
        .body(Body::empty())
        .unwrap();

    let (status, headers, body) = send_request(&ctx.router, req).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["success"], false);
    assert!(body["errors"].is_null());
    assert_eq!(body["path"], "/api/v1/tidak-ada");
    assert!(body["timestamp"].as_str().is_some());
    assert!(Uuid::parse_str(headers.get("x-request-id").unwrap().to_str().unwrap()).is_ok());
}

#[tokio::test]
async fn cors_allows_wildcard_subdomain_and_rejects_untrusted_origin() {
    let ctx = TestContext::new().await;

    let allowed_req = Request::builder()
        .method(Method::OPTIONS)
        .uri("/api/v1/health")
        .header(header::ORIGIN, "http://acme.localhost:23000")
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
        .body(Body::empty())
        .unwrap();
    let (status, headers, _) = send_request(&ctx.router, allowed_req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap()
            .to_str()
            .unwrap(),
        "http://acme.localhost:23000"
    );
    assert_eq!(
        headers
            .get(header::ACCESS_CONTROL_ALLOW_CREDENTIALS)
            .unwrap()
            .to_str()
            .unwrap(),
        "true"
    );

    let denied_req = Request::builder()
        .method(Method::OPTIONS)
        .uri("/api/v1/health")
        .header(header::ORIGIN, "https://attacker.example")
        .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
        .body(Body::empty())
        .unwrap();
    let (_, denied_headers, _) = send_request(&ctx.router, denied_req).await;
    assert!(
        denied_headers
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none()
    );
}

#[tokio::test]
async fn tenant_resolution_handles_ports_headers_cache_and_inactive_state() {
    let ctx = TestContext::new().await;
    let tenant_id = Uuid::now_v7();
    let slug = format!("acme-{}", &tenant_id.simple().to_string()[..8]);
    ctx.redis.invalidate_tenant_by_slug(&slug).await.unwrap();

    sqlx::query("INSERT INTO tenants (id, name, slug) VALUES ($1, $2, $3)")
        .bind(tenant_id)
        .bind("Acme Corp")
        .bind(&slug)
        .execute(&ctx.app_pool)
        .await
        .unwrap();

    let probe_router = router_with_tenant_probe(ctx.state.clone());

    let host_req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/_probe/tenant")
        .header(header::HOST, format!("{slug}.localhost:28080"))
        .body(Body::empty())
        .unwrap();
    let (status, _, body) = send_request(&probe_router, host_req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["data"]["slug"], slug);

    assert!(
        ctx.redis.get_tenant_by_slug(&slug).await.unwrap().is_some(),
        "tenant profile must be cached in Redis after first lookup"
    );

    let header_req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/_probe/tenant")
        .header(header::HOST, "127.0.0.1:28080")
        .header("x-tenant-slug", &slug)
        .body(Body::empty())
        .unwrap();
    let (hdr_status, _, _) = send_request(&probe_router, header_req).await;
    assert_eq!(hdr_status, StatusCode::OK);

    let conflict_req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/_probe/tenant")
        .header(header::HOST, format!("{slug}.localhost:28080"))
        .header("x-tenant-slug", "other-tenant")
        .body(Body::empty())
        .unwrap();
    let (conflict_status, _, conflict_body) = send_request(&probe_router, conflict_req).await;
    assert_eq!(conflict_status, StatusCode::BAD_REQUEST);
    assert_eq!(conflict_body["path"], "/api/v1/_probe/tenant");

    let untrusted_router = router_with_tenant_probe(ctx.build_state_with_trust_header(false));
    let untrusted_req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/_probe/tenant")
        .header(header::HOST, "localhost:28080")
        .header("x-tenant-slug", &slug)
        .body(Body::empty())
        .unwrap();
    let (untrusted_status, _, _) = send_request(&untrusted_router, untrusted_req).await;
    assert_eq!(untrusted_status, StatusCode::BAD_REQUEST);

    sqlx::query("UPDATE tenants SET is_active = false WHERE id = $1")
        .bind(tenant_id)
        .execute(&ctx.admin_pool)
        .await
        .unwrap();
    ctx.redis.invalidate_tenant_by_slug(&slug).await.unwrap();

    let inactive_req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/_probe/tenant")
        .header(header::HOST, format!("{slug}.localhost:28080"))
        .body(Body::empty())
        .unwrap();
    let (inactive_status, _, _) = send_request(&probe_router, inactive_req).await;
    assert_eq!(inactive_status, StatusCode::FORBIDDEN);

    ctx.redis.invalidate_tenant_by_slug(&slug).await.unwrap();
    ctx.reset().await;
}

#[tokio::test]
async fn validation_errors_return_422_with_camel_case_field_array() {
    let ctx = TestContext::new().await;
    let req = common::json_request(
        Method::POST,
        "/api/v1/auth/register",
        "localhost:28080",
        None,
        Some(serde_json::json!({
            "tenantName": "X",
            "tenantSlug": "INVALID SLUG!",
            "adminName": "A",
            "adminEmail": "not-an-email",
            "adminPassword": "123"
        })),
    );
    let (status, _, body) = send_request(&ctx.router, req).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["success"], false);
    assert_eq!(body["message"], "Validation failed");
    assert_eq!(body["path"], "/api/v1/auth/register");

    let fields: Vec<&str> = body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["field"].as_str().unwrap())
        .collect();
    assert!(fields.contains(&"adminEmail"));
    assert!(fields.contains(&"adminPassword"));
    assert!(fields.contains(&"tenantSlug"));
}
