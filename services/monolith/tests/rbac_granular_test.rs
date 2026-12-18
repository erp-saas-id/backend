#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::{Method, StatusCode};
use common::{TestContext, json_request, login_cookies, register_tenant, send_request};
use serde_json::{Value, json};
use std::collections::HashMap;
use uuid::Uuid;

async fn fetch_permission_map(
    ctx: &TestContext,
    host: &str,
    cookie: &str,
) -> HashMap<String, String> {
    let req = json_request(Method::GET, "/api/v1/permissions", host, Some(cookie), None);
    let (status, _, body) = send_request(&ctx.router, req).await;
    assert_eq!(status, StatusCode::OK);
    body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["code"].as_str().unwrap().to_string(),
                p["id"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

async fn fetch_roles(ctx: &TestContext, host: &str, cookie: &str) -> Vec<Value> {
    let req = json_request(Method::GET, "/api/v1/roles", host, Some(cookie), None);
    let (status, _, body) = send_request(&ctx.router, req).await;
    assert_eq!(status, StatusCode::OK);
    body["data"].as_array().unwrap().clone()
}

#[tokio::test]
async fn granular_permissions_enforce_and_logic_and_realtime_redis_invalidation() {
    let ctx = TestContext::new().await;
    let slug = "rbac-live";
    let host = format!("{slug}.localhost:28080");
    register_tenant(&ctx, "RBAC Corp", slug, "owner@rbac.test", "StrongPass123").await;
    let (owner_access, _, _) = login_cookies(&ctx, slug, "owner@rbac.test", "StrongPass123").await;
    let owner_cookie = format!("access_token={owner_access}");

    let perm_map = fetch_permission_map(&ctx, &host, &owner_cookie).await;
    assert_eq!(perm_map.len(), 38);

    let role_view_id = &perm_map["rbac:role:view"];
    let rp_assign_id = &perm_map["rbac:role_permission:assign"];

    let create_role_req = json_request(
        Method::POST,
        "/api/v1/roles",
        &host,
        Some(&owner_cookie),
        Some(json!({
            "name": "Operator Peran",
            "description": "Hanya boleh lihat role dan assign permission",
            "permissionIds": [role_view_id, rp_assign_id]
        })),
    );
    let (cr_status, _, cr_body) = send_request(&ctx.router, create_role_req).await;
    assert_eq!(cr_status, StatusCode::CREATED);
    let custom_role_id = cr_body["data"]["id"].as_str().unwrap().to_string();

    let create_user_req = json_request(
        Method::POST,
        "/api/v1/users",
        &host,
        Some(&owner_cookie),
        Some(json!({
            "email": "operator@rbac.test",
            "password": "OperatorPass123",
            "name": "Operator Satu",
            "roleIds": [custom_role_id]
        })),
    );
    let (cu_status, _, _) = send_request(&ctx.router, create_user_req).await;
    assert_eq!(cu_status, StatusCode::CREATED);

    let (op_access, _, _) =
        login_cookies(&ctx, slug, "operator@rbac.test", "OperatorPass123").await;
    let op_cookie = format!("access_token={op_access}");

    let view_roles_req = json_request(Method::GET, "/api/v1/roles", &host, Some(&op_cookie), None);
    let (vr_status, _, _) = send_request(&ctx.router, view_roles_req).await;
    assert_eq!(vr_status, StatusCode::OK);

    let sync_req = json_request(
        Method::PUT,
        &format!("/api/v1/roles/{custom_role_id}/permissions"),
        &host,
        Some(&op_cookie),
        Some(json!({ "permissionIds": [role_view_id] })),
    );
    let (sync_status, _, _) = send_request(&ctx.router, sync_req).await;
    assert_eq!(
        sync_status,
        StatusCode::FORBIDDEN,
        "PUT role permissions requires BOTH assign AND revoke"
    );

    let revoke_req = json_request(
        Method::DELETE,
        &format!("/api/v1/roles/{custom_role_id}/permissions/{role_view_id}"),
        &host,
        Some(&owner_cookie),
        None,
    );
    let (rev_status, _, _) = send_request(&ctx.router, revoke_req).await;
    assert_eq!(rev_status, StatusCode::OK);

    let immediate_denied_req =
        json_request(Method::GET, "/api/v1/roles", &host, Some(&op_cookie), None);
    let (denied_status, _, _) = send_request(&ctx.router, immediate_denied_req).await;
    assert_eq!(
        denied_status,
        StatusCode::FORBIDDEN,
        "revoked permission must take effect immediately via Redis invalidation"
    );

    ctx.redis.invalidate_tenant_by_slug(slug).await.unwrap();
    ctx.reset().await;
}

#[tokio::test]
async fn protects_system_owner_role_last_owner_and_deactivation() {
    let ctx = TestContext::new().await;
    let slug = "owner-guard";
    let host = format!("{slug}.localhost:28080");
    let reg = register_tenant(
        &ctx,
        "Guard Corp",
        slug,
        "owner1@guard.test",
        "StrongPass123",
    )
    .await;
    let owner1_id = Uuid::parse_str(reg["ownerUserId"].as_str().unwrap()).unwrap();
    let (owner_access, _, _) =
        login_cookies(&ctx, slug, "owner1@guard.test", "StrongPass123").await;
    let owner_cookie = format!("access_token={owner_access}");

    let perm_map = fetch_permission_map(&ctx, &host, &owner_cookie).await;
    let roles = fetch_roles(&ctx, &host, &owner_cookie).await;
    let owner_role_id = roles.iter().find(|r| r["name"] == "Owner").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let staff_role_id = roles.iter().find(|r| r["name"] == "Staff").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    let del_owner_role = json_request(
        Method::DELETE,
        &format!("/api/v1/roles/{owner_role_id}"),
        &host,
        Some(&owner_cookie),
        None,
    );
    assert_eq!(
        send_request(&ctx.router, del_owner_role).await.0,
        StatusCode::CONFLICT
    );

    let rename_owner_role = json_request(
        Method::PATCH,
        &format!("/api/v1/roles/{owner_role_id}"),
        &host,
        Some(&owner_cookie),
        Some(json!({ "name": "SuperAdmin" })),
    );
    assert_eq!(
        send_request(&ctx.router, rename_owner_role).await.0,
        StatusCode::CONFLICT
    );

    let strip_perm = json_request(
        Method::DELETE,
        &format!(
            "/api/v1/roles/{owner_role_id}/permissions/{}",
            perm_map["rbac:role:view"]
        ),
        &host,
        Some(&owner_cookie),
        None,
    );
    assert_eq!(
        send_request(&ctx.router, strip_perm).await.0,
        StatusCode::CONFLICT
    );

    let deactivate_last = json_request(
        Method::PATCH,
        &format!("/api/v1/users/{owner1_id}"),
        &host,
        Some(&owner_cookie),
        Some(json!({ "isActive": false })),
    );
    assert_eq!(
        send_request(&ctx.router, deactivate_last).await.0,
        StatusCode::CONFLICT
    );

    let delete_last = json_request(
        Method::DELETE,
        &format!("/api/v1/users/{owner1_id}"),
        &host,
        Some(&owner_cookie),
        None,
    );
    assert_eq!(
        send_request(&ctx.router, delete_last).await.0,
        StatusCode::CONFLICT
    );

    let demote_last = json_request(
        Method::PUT,
        &format!("/api/v1/users/{owner1_id}/roles"),
        &host,
        Some(&owner_cookie),
        Some(json!({ "roleIds": [staff_role_id] })),
    );
    assert_eq!(
        send_request(&ctx.router, demote_last).await.0,
        StatusCode::CONFLICT
    );

    let create_owner2 = json_request(
        Method::POST,
        "/api/v1/users",
        &host,
        Some(&owner_cookie),
        Some(json!({
            "email": "owner2@guard.test",
            "password": "StrongPass123",
            "name": "Owner Kedua",
            "roleIds": [owner_role_id]
        })),
    );
    let (co2_status, _, co2_body) = send_request(&ctx.router, create_owner2).await;
    assert_eq!(co2_status, StatusCode::CREATED);
    let owner2_id = co2_body["data"]["id"].as_str().unwrap().to_string();

    let (o2_access, o2_refresh, _) =
        login_cookies(&ctx, slug, "owner2@guard.test", "StrongPass123").await;
    let o2_cookie = format!("access_token={o2_access}");

    let deactivate_o2 = json_request(
        Method::PATCH,
        &format!("/api/v1/users/{owner2_id}"),
        &host,
        Some(&owner_cookie),
        Some(json!({ "isActive": false })),
    );
    assert_eq!(
        send_request(&ctx.router, deactivate_o2).await.0,
        StatusCode::OK
    );

    let blocked_me = json_request(
        Method::GET,
        "/api/v1/auth/me",
        &host,
        Some(&o2_cookie),
        None,
    );
    assert_eq!(
        send_request(&ctx.router, blocked_me).await.0,
        StatusCode::UNAUTHORIZED
    );

    let blocked_ref = json_request(
        Method::POST,
        "/api/v1/auth/refresh-token",
        &host,
        Some(&format!("refresh_token={o2_refresh}")),
        None,
    );
    assert_eq!(
        send_request(&ctx.router, blocked_ref).await.0,
        StatusCode::UNAUTHORIZED
    );

    ctx.redis.invalidate_tenant_by_slug(slug).await.unwrap();
    ctx.reset().await;
}
