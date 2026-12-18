#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use common::{
    TestContext, extract_cookie_value, json_request, login_cookies, register_tenant, send_request,
};
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn register_tenant_seeds_roles_permissions_and_coa_atomically() {
    let ctx = TestContext::new().await;
    let data = register_tenant(
        &ctx,
        "Acme Corp",
        "acme-auth",
        "owner@acme.test",
        "StrongPass123",
    )
    .await;
    let tenant_id = Uuid::parse_str(data["tenantId"].as_str().unwrap()).unwrap();

    let (access, _, _) = login_cookies(&ctx, "acme-auth", "owner@acme.test", "StrongPass123").await;
    let roles_req = json_request(
        Method::GET,
        "/api/v1/roles",
        "acme-auth.localhost:28080",
        Some(&format!("access_token={access}")),
        None,
    );
    let (roles_status, _, roles_body) = send_request(&ctx.router, roles_req).await;
    assert_eq!(roles_status, StatusCode::OK);
    let roles = roles_body["data"].as_array().unwrap();
    assert_eq!(roles.len(), 3);

    let owner = roles.iter().find(|r| r["name"] == "Owner").unwrap();
    let manager = roles.iter().find(|r| r["name"] == "Manager").unwrap();
    let staff = roles.iter().find(|r| r["name"] == "Staff").unwrap();
    assert_eq!(owner["permissions"].as_array().unwrap().len(), 38);
    assert_eq!(manager["permissions"].as_array().unwrap().len(), 26);
    assert_eq!(staff["permissions"].as_array().unwrap().len(), 8);

    let coa_codes: Vec<String> =
        sqlx::query_scalar("SELECT code FROM accounts WHERE tenant_id = $1 ORDER BY code ASC")
            .bind(tenant_id)
            .fetch_all(&ctx.admin_pool)
            .await
            .unwrap();
    assert_eq!(coa_codes, vec!["1001", "1002", "1003", "4001"]);

    let dup_req = json_request(
        Method::POST,
        "/api/v1/auth/register",
        "localhost:28080",
        None,
        Some(json!({
            "tenantName": "Acme Dup",
            "tenantSlug": "acme-auth",
            "adminName": "Dup Owner",
            "adminEmail": "dup@acme.test",
            "adminPassword": "StrongPass123"
        })),
    );
    let (dup_status, _, _) = send_request(&ctx.router, dup_req).await;
    assert_eq!(dup_status, StatusCode::CONFLICT);

    ctx.redis
        .invalidate_tenant_by_slug("acme-auth")
        .await
        .unwrap();
    ctx.reset().await;
}

#[tokio::test]
async fn login_sets_cookies_supports_bearer_and_blocks_cross_tenant_jwt() {
    let ctx = TestContext::new().await;
    register_tenant(
        &ctx,
        "Tenant One",
        "tenant-one",
        "owner@one.test",
        "StrongPass123",
    )
    .await;
    register_tenant(
        &ctx,
        "Tenant Two",
        "tenant-two",
        "owner@two.test",
        "StrongPass123",
    )
    .await;

    let login_req = json_request(
        Method::POST,
        "/api/v1/auth/login",
        "tenant-one.localhost:28080",
        None,
        Some(json!({ "email": "owner@one.test", "password": "StrongPass123" })),
    );
    let (status, headers, _) = send_request(&ctx.router, login_req).await;
    assert_eq!(status, StatusCode::OK);

    let set_cookies: Vec<&str> = headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .collect();
    assert!(
        set_cookies.iter().any(|c| c.starts_with("access_token=")
            && c.contains("HttpOnly")
            && c.contains("Path=/"))
    );
    assert!(set_cookies.iter().any(|c| c.starts_with("refresh_token=")
        && c.contains("HttpOnly")
        && c.contains("Path=/api/v1/auth")));

    let access = extract_cookie_value(&headers, "access_token").unwrap();

    let bearer_req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/auth/me")
        .header(header::HOST, "tenant-one.localhost:28080")
        .header(header::AUTHORIZATION, format!("Bearer {access}"))
        .body(Body::empty())
        .unwrap();
    let (me_status, _, me_body) = send_request(&ctx.router, bearer_req).await;
    assert_eq!(me_status, StatusCode::OK);
    assert_eq!(me_body["data"]["tenantSlug"], "tenant-one");

    let cross_req = Request::builder()
        .method(Method::GET)
        .uri("/api/v1/auth/me")
        .header(header::HOST, "tenant-two.localhost:28080")
        .header(header::AUTHORIZATION, format!("Bearer {access}"))
        .body(Body::empty())
        .unwrap();
    let (cross_status, _, _) = send_request(&ctx.router, cross_req).await;
    assert_eq!(cross_status, StatusCode::UNAUTHORIZED);

    ctx.redis
        .invalidate_tenant_by_slug("tenant-one")
        .await
        .unwrap();
    ctx.redis
        .invalidate_tenant_by_slug("tenant-two")
        .await
        .unwrap();
    ctx.reset().await;
}

#[tokio::test]
async fn refresh_rotation_reuse_detection_and_logout_invalidate_family() {
    let ctx = TestContext::new().await;
    register_tenant(
        &ctx,
        "Rotasi Corp",
        "rotasi-corp",
        "owner@rotasi.test",
        "StrongPass123",
    )
    .await;

    let (_, refresh_1, _) =
        login_cookies(&ctx, "rotasi-corp", "owner@rotasi.test", "StrongPass123").await;

    let refresh_req = json_request(
        Method::POST,
        "/api/v1/auth/refresh-token",
        "rotasi-corp.localhost:28080",
        Some(&format!("refresh_token={refresh_1}")),
        None,
    );
    let (ref_status, ref_headers, _) = send_request(&ctx.router, refresh_req).await;
    assert_eq!(ref_status, StatusCode::OK);
    let refresh_2 = extract_cookie_value(&ref_headers, "refresh_token").unwrap();
    assert_ne!(refresh_1, refresh_2);

    let replay_req = json_request(
        Method::POST,
        "/api/v1/auth/refresh-token",
        "rotasi-corp.localhost:28080",
        Some(&format!("refresh_token={refresh_1}")),
        None,
    );
    let (replay_status, _, _) = send_request(&ctx.router, replay_req).await;
    assert_eq!(replay_status, StatusCode::UNAUTHORIZED);

    let post_reuse_req = json_request(
        Method::POST,
        "/api/v1/auth/refresh-token",
        "rotasi-corp.localhost:28080",
        Some(&format!("refresh_token={refresh_2}")),
        None,
    );
    let (post_status, _, _) = send_request(&ctx.router, post_reuse_req).await;
    assert_eq!(post_status, StatusCode::UNAUTHORIZED);

    let (access_new, refresh_new, _) =
        login_cookies(&ctx, "rotasi-corp", "owner@rotasi.test", "StrongPass123").await;
    let logout_req = json_request(
        Method::POST,
        "/api/v1/auth/logout",
        "rotasi-corp.localhost:28080",
        Some(&format!(
            "access_token={access_new}; refresh_token={refresh_new}"
        )),
        None,
    );
    let (logout_status, _, _) = send_request(&ctx.router, logout_req).await;
    assert_eq!(logout_status, StatusCode::OK);

    let after_logout_req = json_request(
        Method::POST,
        "/api/v1/auth/refresh-token",
        "rotasi-corp.localhost:28080",
        Some(&format!("refresh_token={refresh_new}")),
        None,
    );
    let (after_status, _, _) = send_request(&ctx.router, after_logout_req).await;
    assert_eq!(after_status, StatusCode::UNAUTHORIZED);

    ctx.redis
        .invalidate_tenant_by_slug("rotasi-corp")
        .await
        .unwrap();
    ctx.reset().await;
}

#[tokio::test]
async fn tenant_profile_update_invalidates_redis_cache() {
    let ctx = TestContext::new().await;
    register_tenant(
        &ctx,
        "Cache Lama",
        "cache-tenant",
        "owner@cache.test",
        "StrongPass123",
    )
    .await;
    let (access, _, _) =
        login_cookies(&ctx, "cache-tenant", "owner@cache.test", "StrongPass123").await;

    let cookie = format!("access_token={access}");
    let get_req = json_request(
        Method::GET,
        "/api/v1/tenant",
        "cache-tenant.localhost:28080",
        Some(&cookie),
        None,
    );
    let (get_status, _, get_body) = send_request(&ctx.router, get_req).await;
    assert_eq!(get_status, StatusCode::OK);
    assert_eq!(get_body["data"]["name"], "Cache Lama");

    let patch_req = json_request(
        Method::PATCH,
        "/api/v1/tenant",
        "cache-tenant.localhost:28080",
        Some(&cookie),
        Some(json!({ "name": "Cache Baru" })),
    );
    let (patch_status, _, patch_body) = send_request(&ctx.router, patch_req).await;
    assert_eq!(patch_status, StatusCode::OK);
    assert_eq!(patch_body["data"]["name"], "Cache Baru");
    assert!(
        ctx.redis
            .get_tenant_by_slug("cache-tenant")
            .await
            .unwrap()
            .is_none()
    );

    let get_after = json_request(
        Method::GET,
        "/api/v1/tenant",
        "cache-tenant.localhost:28080",
        Some(&cookie),
        None,
    );
    let (_, _, _) = send_request(&ctx.router, get_after).await;
    let recached = ctx
        .redis
        .get_tenant_by_slug("cache-tenant")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(recached.name, "Cache Baru");

    ctx.redis
        .invalidate_tenant_by_slug("cache-tenant")
        .await
        .unwrap();
    ctx.reset().await;
}
