#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::{Method, StatusCode};
use common::{TestContext, json_request, login_cookies, register_tenant, send_request};
use serde_json::json;
use tokio::task::JoinSet;

#[tokio::test]
async fn inventory_crud_low_stock_and_delete_protections() {
    let ctx = TestContext::new().await;
    let slug = "inv-crud";
    let host = format!("{slug}.localhost:28080");
    register_tenant(&ctx, "Inv Corp", slug, "owner@inv.test", "StrongPass123").await;
    let (access, _, _) = login_cookies(&ctx, slug, "owner@inv.test", "StrongPass123").await;
    let cookie = format!("access_token={access}");

    let p_res = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/products",
            &host,
            Some(&cookie),
            Some(json!({
                "sku": "SKU-001",
                "name": "Kertas A4",
                "description": "Rim 80gsm",
                "purchasePrice": 40000,
                "sellingPrice": 55000,
                "minStock": 10
            })),
        ),
    )
    .await;
    assert_eq!(p_res.0, StatusCode::CREATED);
    let product_id = p_res.2["data"]["id"].as_str().unwrap().to_string();

    let wh_res = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/warehouses",
            &host,
            Some(&cookie),
            Some(json!({
                "code": "WH-JKT",
                "name": "Gudang Jakarta",
                "address": "Jakarta Selatan"
            })),
        ),
    )
    .await;
    assert_eq!(wh_res.0, StatusCode::CREATED);
    let warehouse_id = wh_res.2["data"]["id"].as_str().unwrap().to_string();

    let mv_in = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/stock-movements",
            &host,
            Some(&cookie),
            Some(json!({
                "movementType": "in",
                "productId": product_id,
                "targetWarehouseId": warehouse_id,
                "quantityDelta": 8,
                "notes": "Stok awal"
            })),
        ),
    )
    .await;
    assert_eq!(mv_in.0, StatusCode::CREATED);
    let movement_id = mv_in.2["data"]["id"].as_str().unwrap().to_string();

    let stocks_res = send_request(
        &ctx.router,
        json_request(
            Method::GET,
            &format!("/api/v1/warehouses/{warehouse_id}/stocks"),
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(stocks_res.0, StatusCode::OK);
    let stock_item = &stocks_res.2["data"][0];
    assert_eq!(stock_item["quantity"], 8);
    assert_eq!(stock_item["minStock"], 10);
    assert_eq!(stock_item["isLowStock"], true);

    let del_prod = send_request(
        &ctx.router,
        json_request(
            Method::DELETE,
            &format!("/api/v1/products/{product_id}"),
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(del_prod.0, StatusCode::CONFLICT);

    let del_wh = send_request(
        &ctx.router,
        json_request(
            Method::DELETE,
            &format!("/api/v1/warehouses/{warehouse_id}"),
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(del_wh.0, StatusCode::CONFLICT);

    let del_mv = send_request(
        &ctx.router,
        json_request(
            Method::DELETE,
            &format!("/api/v1/stock-movements/{movement_id}"),
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(del_mv.0, StatusCode::OK);

    let stocks_after = send_request(
        &ctx.router,
        json_request(
            Method::GET,
            &format!("/api/v1/warehouses/{warehouse_id}/stocks"),
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(stocks_after.2["data"][0]["quantity"], 0);

    let audit_res = send_request(
        &ctx.router,
        json_request(
            Method::GET,
            "/api/v1/audit-logs?limit=50",
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(audit_res.0, StatusCode::OK);
    let actions: Vec<&str> = audit_res.2["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["action"].as_str().unwrap())
        .collect();
    assert!(actions.contains(&"product.created"));
    assert!(actions.contains(&"warehouse.created"));
    assert!(actions.contains(&"stock.in"));
    assert!(actions.contains(&"stock.movement.deleted"));

    ctx.redis.invalidate_tenant_by_slug(slug).await.unwrap();
    ctx.reset().await;
}

#[tokio::test]
async fn concurrent_stock_out_prevents_oversell_and_bidirectional_transfers_avoid_deadlock() {
    let ctx = TestContext::new().await;
    let slug = "inv-conc";
    let host = format!("{slug}.localhost:28080");
    register_tenant(&ctx, "Conc Corp", slug, "owner@conc.test", "StrongPass123").await;
    let (access, _, _) = login_cookies(&ctx, slug, "owner@conc.test", "StrongPass123").await;
    let cookie = format!("access_token={access}");

    let prod = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/products",
            &host,
            Some(&cookie),
            Some(json!({
                "sku": "SKU-CONC",
                "name": "Barang Konkuren",
                "purchasePrice": 10000,
                "sellingPrice": 15000,
                "minStock": 5
            })),
        ),
    )
    .await;
    let product_id = prod.2["data"]["id"].as_str().unwrap().to_string();

    let wh_a = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/warehouses",
            &host,
            Some(&cookie),
            Some(json!({ "code": "WH-A", "name": "Gudang A" })),
        ),
    )
    .await;
    let wh_a_id = wh_a.2["data"]["id"].as_str().unwrap().to_string();

    let wh_b = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/warehouses",
            &host,
            Some(&cookie),
            Some(json!({ "code": "WH-B", "name": "Gudang B" })),
        ),
    )
    .await;
    let wh_b_id = wh_b.2["data"]["id"].as_str().unwrap().to_string();

    send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/stock-movements",
            &host,
            Some(&cookie),
            Some(json!({
                "movementType": "in",
                "productId": product_id,
                "targetWarehouseId": wh_a_id,
                "quantityDelta": 100
            })),
        ),
    )
    .await;

    let mut out_set = JoinSet::new();
    for _ in 0..5 {
        let router = ctx.router.clone();
        let h = host.clone();
        let c = cookie.clone();
        let pid = product_id.clone();
        let wid = wh_a_id.clone();
        out_set.spawn(async move {
            send_request(
                &router,
                json_request(
                    Method::POST,
                    "/api/v1/stock-movements",
                    &h,
                    Some(&c),
                    Some(json!({
                        "movementType": "out",
                        "productId": pid,
                        "sourceWarehouseId": wid,
                        "quantityDelta": 30
                    })),
                ),
            )
            .await
            .0
        });
    }

    let mut created_count = 0;
    let mut conflict_count = 0;
    while let Some(res) = out_set.join_next().await {
        match res.unwrap() {
            StatusCode::CREATED => created_count += 1,
            StatusCode::CONFLICT => conflict_count += 1,
            other => panic!("unexpected status during concurrent stock out: {other}"),
        }
    }
    assert_eq!(created_count, 3);
    assert_eq!(conflict_count, 2);

    let stock_a_after_out = send_request(
        &ctx.router,
        json_request(
            Method::GET,
            &format!("/api/v1/warehouses/{wh_a_id}/stocks"),
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(stock_a_after_out.2["data"][0]["quantity"], 10);

    send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/stock-movements",
            &host,
            Some(&cookie),
            Some(json!({
                "movementType": "in",
                "productId": product_id,
                "targetWarehouseId": wh_a_id,
                "quantityDelta": 90
            })),
        ),
    )
    .await;
    send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/stock-movements",
            &host,
            Some(&cookie),
            Some(json!({
                "movementType": "in",
                "productId": product_id,
                "targetWarehouseId": wh_b_id,
                "quantityDelta": 100
            })),
        ),
    )
    .await;

    let mut tx_set = JoinSet::new();
    for i in 0..8 {
        let router = ctx.router.clone();
        let h = host.clone();
        let c = cookie.clone();
        let pid = product_id.clone();
        let (src, dst, qty) = if i % 2 == 0 {
            (wh_a_id.clone(), wh_b_id.clone(), 5)
        } else {
            (wh_b_id.clone(), wh_a_id.clone(), 3)
        };
        tx_set.spawn(async move {
            send_request(
                &router,
                json_request(
                    Method::POST,
                    "/api/v1/stock-movements",
                    &h,
                    Some(&c),
                    Some(json!({
                        "movementType": "transfer",
                        "productId": pid,
                        "sourceWarehouseId": src,
                        "targetWarehouseId": dst,
                        "quantityDelta": qty
                    })),
                ),
            )
            .await
            .0
        });
    }

    while let Some(res) = tx_set.join_next().await {
        assert_eq!(res.unwrap(), StatusCode::CREATED);
    }

    let qty_a = send_request(
        &ctx.router,
        json_request(
            Method::GET,
            &format!("/api/v1/warehouses/{wh_a_id}/stocks"),
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await
    .2["data"][0]["quantity"]
        .as_i64()
        .unwrap();

    let qty_b = send_request(
        &ctx.router,
        json_request(
            Method::GET,
            &format!("/api/v1/warehouses/{wh_b_id}/stocks"),
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await
    .2["data"][0]["quantity"]
        .as_i64()
        .unwrap();

    assert_eq!(qty_a, 92);
    assert_eq!(qty_b, 108);
    assert_eq!(qty_a + qty_b, 200);

    ctx.redis.invalidate_tenant_by_slug(slug).await.unwrap();
    ctx.reset().await;
}

#[tokio::test]
async fn stock_movements_enforce_granular_permission_per_movement_type() {
    let ctx = TestContext::new().await;
    let slug = "inv-perm";
    let host = format!("{slug}.localhost:28080");
    register_tenant(&ctx, "Perm Corp", slug, "owner@perm.test", "StrongPass123").await;
    let (owner_access, _, _) = login_cookies(&ctx, slug, "owner@perm.test", "StrongPass123").await;
    let owner_cookie = format!("access_token={owner_access}");

    let roles_res = send_request(
        &ctx.router,
        json_request(
            Method::GET,
            "/api/v1/roles",
            &host,
            Some(&owner_cookie),
            None,
        ),
    )
    .await;
    let staff_role_id = roles_res.2["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "Staff")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/users",
            &host,
            Some(&owner_cookie),
            Some(json!({
                "email": "staff@perm.test",
                "password": "StaffPassword123",
                "name": "Staff Gudang",
                "roleIds": [staff_role_id]
            })),
        ),
    )
    .await;

    let prod = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/products",
            &host,
            Some(&owner_cookie),
            Some(json!({
                "sku": "SKU-STAFF",
                "name": "Barang Staff",
                "purchasePrice": 1000,
                "sellingPrice": 2000,
                "minStock": 1
            })),
        ),
    )
    .await;
    let product_id = prod.2["data"]["id"].as_str().unwrap().to_string();

    let wh1 = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/warehouses",
            &host,
            Some(&owner_cookie),
            Some(json!({ "code": "WH-1", "name": "Gudang 1" })),
        ),
    )
    .await;
    let wh1_id = wh1.2["data"]["id"].as_str().unwrap().to_string();

    let wh2 = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/warehouses",
            &host,
            Some(&owner_cookie),
            Some(json!({ "code": "WH-2", "name": "Gudang 2" })),
        ),
    )
    .await;
    let wh2_id = wh2.2["data"]["id"].as_str().unwrap().to_string();

    let (staff_access, _, _) =
        login_cookies(&ctx, slug, "staff@perm.test", "StaffPassword123").await;
    let staff_cookie = format!("access_token={staff_access}");

    let staff_in = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/stock-movements",
            &host,
            Some(&staff_cookie),
            Some(json!({
                "movementType": "in",
                "productId": product_id,
                "targetWarehouseId": wh1_id,
                "quantityDelta": 10
            })),
        ),
    )
    .await;
    assert_eq!(staff_in.0, StatusCode::CREATED);

    let staff_transfer = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/stock-movements",
            &host,
            Some(&staff_cookie),
            Some(json!({
                "movementType": "transfer",
                "productId": product_id,
                "sourceWarehouseId": wh1_id,
                "targetWarehouseId": wh2_id,
                "quantityDelta": 5
            })),
        ),
    )
    .await;
    assert_eq!(staff_transfer.0, StatusCode::FORBIDDEN);

    ctx.redis.invalidate_tenant_by_slug(slug).await.unwrap();
    ctx.reset().await;
}
