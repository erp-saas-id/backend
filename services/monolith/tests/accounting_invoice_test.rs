#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use axum::http::{Method, StatusCode};
use common::{TestContext, json_request, login_cookies, register_tenant, send_request};
use serde_json::{Value, json};

async fn fetch_accounts(ctx: &TestContext, host: &str, cookie: &str) -> Vec<Value> {
    let res = send_request(
        &ctx.router,
        json_request(Method::GET, "/api/v1/accounts", host, Some(cookie), None),
    )
    .await;
    assert_eq!(res.0, StatusCode::OK);
    res.2["data"].as_array().unwrap().clone()
}

#[tokio::test]
async fn coa_crud_and_system_or_used_account_protections() {
    let ctx = TestContext::new().await;
    let slug = "acc-coa";
    let host = format!("{slug}.localhost:28080");
    register_tenant(&ctx, "COA Corp", slug, "owner@coa.test", "StrongPass123").await;
    let (access, _, _) = login_cookies(&ctx, slug, "owner@coa.test", "StrongPass123").await;
    let cookie = format!("access_token={access}");

    let accounts = fetch_accounts(&ctx, &host, &cookie).await;
    assert_eq!(accounts.len(), 4);
    let kas = accounts.iter().find(|a| a["code"] == "1001").unwrap();
    let kas_id = kas["id"].as_str().unwrap();

    let rename_sys_code = send_request(
        &ctx.router,
        json_request(
            Method::PATCH,
            &format!("/api/v1/accounts/{kas_id}"),
            &host,
            Some(&cookie),
            Some(json!({ "code": "1099" })),
        ),
    )
    .await;
    assert_eq!(rename_sys_code.0, StatusCode::CONFLICT);

    let deactivate_sys = send_request(
        &ctx.router,
        json_request(
            Method::PATCH,
            &format!("/api/v1/accounts/{kas_id}"),
            &host,
            Some(&cookie),
            Some(json!({ "isActive": false })),
        ),
    )
    .await;
    assert_eq!(deactivate_sys.0, StatusCode::CONFLICT);

    let delete_sys = send_request(
        &ctx.router,
        json_request(
            Method::DELETE,
            &format!("/api/v1/accounts/{kas_id}"),
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(delete_sys.0, StatusCode::CONFLICT);

    let create_acc = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/accounts",
            &host,
            Some(&cookie),
            Some(json!({
                "code": "5001",
                "name": "Beban Operasional",
                "accountType": "expense"
            })),
        ),
    )
    .await;
    assert_eq!(create_acc.0, StatusCode::CREATED);
    let custom_id = create_acc.2["data"]["id"].as_str().unwrap().to_string();

    let update_acc = send_request(
        &ctx.router,
        json_request(
            Method::PATCH,
            &format!("/api/v1/accounts/{custom_id}"),
            &host,
            Some(&cookie),
            Some(json!({ "name": "Beban Listrik" })),
        ),
    )
    .await;
    assert_eq!(update_acc.0, StatusCode::OK);
    assert_eq!(update_acc.2["data"]["name"], "Beban Listrik");

    let delete_custom = send_request(
        &ctx.router,
        json_request(
            Method::DELETE,
            &format!("/api/v1/accounts/{custom_id}"),
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(delete_custom.0, StatusCode::OK);

    ctx.redis.invalidate_tenant_by_slug(slug).await.unwrap();
    ctx.reset().await;
}

#[tokio::test]
async fn end_to_end_sales_invoice_double_entry_rollback_void_and_trial_balance() {
    let ctx = TestContext::new().await;
    let slug = "e2e-erp";
    let host = format!("{slug}.localhost:28080");
    register_tenant(&ctx, "E2E ERP", slug, "owner@e2e.test", "StrongPass123").await;
    let (access, _, _) = login_cookies(&ctx, slug, "owner@e2e.test", "StrongPass123").await;
    let cookie = format!("access_token={access}");

    let prod = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/products",
            &host,
            Some(&cookie),
            Some(json!({
                "sku": "LAPTOP-01",
                "name": "Laptop Pro",
                "purchasePrice": 8000000,
                "sellingPrice": 10000000,
                "minStock": 2
            })),
        ),
    )
    .await;
    assert_eq!(prod.0, StatusCode::CREATED);
    let product_id = prod.2["data"]["id"].as_str().unwrap().to_string();

    let wh = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/warehouses",
            &host,
            Some(&cookie),
            Some(json!({ "code": "WH-MAIN", "name": "Gudang Utama" })),
        ),
    )
    .await;
    assert_eq!(wh.0, StatusCode::CREATED);
    let warehouse_id = wh.2["data"]["id"].as_str().unwrap().to_string();

    let stock_in = send_request(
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
                "quantityDelta": 10,
                "notes": "Stok awal"
            })),
        ),
    )
    .await;
    assert_eq!(stock_in.0, StatusCode::CREATED);

    let failed_inv = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/invoices",
            &host,
            Some(&cookie),
            Some(json!({
                "invoiceNumber": "INV-FAIL-01",
                "customerName": "PT Gagal",
                "paymentMethod": "cash",
                "items": [{
                    "productId": product_id,
                    "warehouseId": warehouse_id,
                    "quantity": 15
                }]
            })),
        ),
    )
    .await;
    assert_eq!(failed_inv.0, StatusCode::CONFLICT);

    let journals_before = send_request(
        &ctx.router,
        json_request(
            Method::GET,
            "/api/v1/journal-entries",
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(journals_before.2["meta"]["total"], 0);

    let cash_inv = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/invoices",
            &host,
            Some(&cookie),
            Some(json!({
                "invoiceNumber": "INV-CASH-01",
                "customerName": "PT Tunai",
                "paymentMethod": "cash",
                "items": [{
                    "productId": product_id,
                    "warehouseId": warehouse_id,
                    "quantity": 3
                }]
            })),
        ),
    )
    .await;
    assert_eq!(cash_inv.0, StatusCode::CREATED);
    assert_eq!(cash_inv.2["data"]["totalAmount"], 30_000_000);
    let cash_inv_id = cash_inv.2["data"]["id"].as_str().unwrap().to_string();

    let credit_inv = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            "/api/v1/invoices",
            &host,
            Some(&cookie),
            Some(json!({
                "invoiceNumber": "INV-CRED-01",
                "customerName": "PT Kredit",
                "paymentMethod": "credit",
                "items": [{
                    "productId": product_id,
                    "warehouseId": warehouse_id,
                    "quantity": 2
                }]
            })),
        ),
    )
    .await;
    assert_eq!(credit_inv.0, StatusCode::CREATED);
    assert_eq!(credit_inv.2["data"]["totalAmount"], 20_000_000);
    let credit_inv_id = credit_inv.2["data"]["id"].as_str().unwrap().to_string();

    let stock_after_sales = send_request(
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
    assert_eq!(stock_after_sales.2["data"][0]["quantity"], 5);

    let del_active_inv = send_request(
        &ctx.router,
        json_request(
            Method::DELETE,
            &format!("/api/v1/invoices/{credit_inv_id}"),
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(del_active_inv.0, StatusCode::CONFLICT);

    let void_res = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            &format!("/api/v1/invoices/{credit_inv_id}/void"),
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(void_res.0, StatusCode::OK);
    assert_eq!(void_res.2["data"]["status"], "voided");

    let double_void = send_request(
        &ctx.router,
        json_request(
            Method::POST,
            &format!("/api/v1/invoices/{credit_inv_id}/void"),
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(double_void.0, StatusCode::CONFLICT);

    let stock_after_void = send_request(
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
    assert_eq!(stock_after_void.2["data"][0]["quantity"], 7);

    let del_voided = send_request(
        &ctx.router,
        json_request(
            Method::DELETE,
            &format!("/api/v1/invoices/{credit_inv_id}"),
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(del_voided.0, StatusCode::OK);

    let list_inv = send_request(
        &ctx.router,
        json_request(Method::GET, "/api/v1/invoices", &host, Some(&cookie), None),
    )
    .await;
    assert_eq!(list_inv.2["meta"]["total"], 1);
    assert_eq!(list_inv.2["data"][0]["id"], cash_inv_id);

    let tb_res = send_request(
        &ctx.router,
        json_request(
            Method::GET,
            "/api/v1/reports/trial-balance",
            &host,
            Some(&cookie),
            None,
        ),
    )
    .await;
    assert_eq!(tb_res.0, StatusCode::OK);
    assert_eq!(tb_res.2["data"]["isBalanced"], true);
    assert_eq!(tb_res.2["data"]["grandTotalDebit"], 70_000_000);
    assert_eq!(tb_res.2["data"]["grandTotalCredit"], 70_000_000);

    let tb_accounts = tb_res.2["data"]["accounts"].as_array().unwrap();
    let kas_tb = tb_accounts.iter().find(|a| a["code"] == "1001").unwrap();
    let ar_tb = tb_accounts.iter().find(|a| a["code"] == "1002").unwrap();
    let rev_tb = tb_accounts.iter().find(|a| a["code"] == "4001").unwrap();
    assert_eq!(kas_tb["netBalance"], 30_000_000);
    assert_eq!(ar_tb["netBalance"], 0);
    assert_eq!(rev_tb["netBalance"], -30_000_000);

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
    let actions: Vec<&str> = audit_res.2["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["action"].as_str().unwrap())
        .collect();
    assert!(actions.contains(&"invoice.created"));
    assert!(actions.contains(&"invoice.voided"));
    assert!(actions.contains(&"invoice.deleted"));

    ctx.redis.invalidate_tenant_by_slug(slug).await.unwrap();
    ctx.reset().await;
}
