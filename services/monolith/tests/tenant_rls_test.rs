#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::TestContext;
use erp_backend::db::TenantTx;
use uuid::Uuid;

async fn seed_tenant_bundle(
    pool: &sqlx::PgPool,
    tenant_id: Uuid,
    slug: &str,
    email: &str,
    perm_id: Uuid,
) -> (Uuid, Uuid, Uuid) {
    sqlx::query("INSERT INTO tenants (id, name, slug) VALUES ($1, $2, $3)")
        .bind(tenant_id)
        .bind(format!("Tenant {slug}"))
        .bind(slug)
        .execute(pool)
        .await
        .unwrap();

    let mut tx = TenantTx::begin(pool, tenant_id).await.unwrap();
    let user_id = Uuid::now_v7();
    let role_id = Uuid::now_v7();
    let account_id = Uuid::now_v7();

    sqlx::query(
        "INSERT INTO users (id, tenant_id, email, password_hash, name) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(user_id)
    .bind(tenant_id)
    .bind(email)
    .bind("hash-placeholder")
    .bind(format!("User {slug}"))
    .execute(tx.conn())
    .await
    .unwrap();

    sqlx::query("INSERT INTO roles (id, tenant_id, name) VALUES ($1, $2, $3)")
        .bind(role_id)
        .bind(tenant_id)
        .bind("Owner")
        .execute(tx.conn())
        .await
        .unwrap();

    sqlx::query(
        "INSERT INTO role_permissions (role_id, permission_id, tenant_id) VALUES ($1, $2, $3)",
    )
    .bind(role_id)
    .bind(perm_id)
    .bind(tenant_id)
    .execute(tx.conn())
    .await
    .unwrap();

    sqlx::query("INSERT INTO user_roles (user_id, role_id, tenant_id) VALUES ($1, $2, $3)")
        .bind(user_id)
        .bind(role_id)
        .bind(tenant_id)
        .execute(tx.conn())
        .await
        .unwrap();

    sqlx::query(
        "INSERT INTO accounts (id, tenant_id, code, name, account_type) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(account_id)
    .bind(tenant_id)
    .bind("1001")
    .bind("Kas")
    .bind("asset")
    .execute(tx.conn())
    .await
    .unwrap();

    let product_id = Uuid::now_v7();
    let warehouse_id = Uuid::now_v7();

    sqlx::query(
        "INSERT INTO products (id, tenant_id, sku, name, purchase_price, selling_price, min_stock) \
         VALUES ($1, $2, $3, $4, 1000, 1500, 5)",
    )
    .bind(product_id)
    .bind(tenant_id)
    .bind(format!("SKU-{slug}"))
    .bind("Produk Uji")
    .execute(tx.conn())
    .await
    .unwrap();

    sqlx::query("INSERT INTO warehouses (id, tenant_id, code, name) VALUES ($1, $2, $3, $4)")
        .bind(warehouse_id)
        .bind(tenant_id)
        .bind("WH-01")
        .bind("Gudang Utama")
        .execute(tx.conn())
        .await
        .unwrap();

    sqlx::query(
        "INSERT INTO warehouse_stocks (id, tenant_id, warehouse_id, product_id, quantity) \
         VALUES ($1, $2, $3, $4, 10)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(warehouse_id)
    .bind(product_id)
    .execute(tx.conn())
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO stock_movements (id, tenant_id, product_id, target_warehouse_id, movement_type, quantity_delta, created_by) \
         VALUES ($1, $2, $3, $4, 'in', 10, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(product_id)
    .bind(warehouse_id)
    .bind(user_id)
    .execute(tx.conn())
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO audit_logs (id, tenant_id, actor_id, entity_type, entity_id, action) \
         VALUES ($1, $2, $3, 'product', $4, 'product.created')",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(user_id)
    .bind(product_id)
    .execute(tx.conn())
    .await
    .unwrap();

    let invoice_id = Uuid::now_v7();
    let entry_id = Uuid::now_v7();

    sqlx::query(
        "INSERT INTO invoices (id, tenant_id, invoice_number, customer_name, payment_method, status, total_amount, created_by) \
         VALUES ($1, $2, $3, 'Pelanggan Uji', 'cash', 'issued', 15000, $4)",
    )
    .bind(invoice_id)
    .bind(tenant_id)
    .bind(format!("INV-{slug}"))
    .bind(user_id)
    .execute(tx.conn())
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO invoice_items (id, tenant_id, invoice_id, product_id, warehouse_id, quantity, unit_price, subtotal) \
         VALUES ($1, $2, $3, $4, $5, 10, 1500, 15000)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(invoice_id)
    .bind(product_id)
    .bind(warehouse_id)
    .execute(tx.conn())
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO journal_entries (id, tenant_id, entry_number, reference_type, reference_id, description, created_by) \
         VALUES ($1, $2, $3, 'invoice', $4, 'Jurnal Uji', $5)",
    )
    .bind(entry_id)
    .bind(tenant_id)
    .bind(format!("JRN-{slug}"))
    .bind(invoice_id)
    .bind(user_id)
    .execute(tx.conn())
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO journal_lines (id, tenant_id, journal_entry_id, account_id, debit, credit, description) \
         VALUES ($1, $2, $3, $4, 15000, 0, 'Debit Kas')",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_id)
    .bind(entry_id)
    .bind(account_id)
    .execute(tx.conn())
    .await
    .unwrap();

    tx.commit().await.unwrap();
    (user_id, role_id, account_id)
}

async fn count_visible_rows(tx: &mut TenantTx<'_>, table: &str) -> i64 {
    let sql = format!("SELECT COUNT(*) FROM {table}");
    sqlx::query_scalar(&sql).fetch_one(tx.conn()).await.unwrap()
}

#[tokio::test]
async fn enforces_rls_isolation_across_core_tables() {
    let ctx = TestContext::new().await;
    let perm_id: Uuid = sqlx::query_scalar("SELECT id FROM permissions WHERE code = $1")
        .bind("tenant:profile:view")
        .fetch_one(&ctx.app_pool)
        .await
        .unwrap();

    let tenant_a = Uuid::now_v7();
    let tenant_b = Uuid::now_v7();

    let (user_a, _, _) = seed_tenant_bundle(
        &ctx.app_pool,
        tenant_a,
        "alpha-rls",
        "a@alpha.test",
        perm_id,
    )
    .await;
    let (user_b, _, _) =
        seed_tenant_bundle(&ctx.app_pool, tenant_b, "beta-rls", "b@beta.test", perm_id).await;

    let tables = [
        "users",
        "roles",
        "role_permissions",
        "user_roles",
        "accounts",
        "products",
        "warehouses",
        "warehouse_stocks",
        "stock_movements",
        "audit_logs",
        "invoices",
        "invoice_items",
        "journal_entries",
        "journal_lines",
    ];

    let mut tx_a = TenantTx::begin(&ctx.app_pool, tenant_a).await.unwrap();
    for table in tables {
        assert_eq!(count_visible_rows(&mut tx_a, table).await, 1);
    }
    let seen_user_a: Uuid = sqlx::query_scalar("SELECT id FROM users")
        .fetch_one(tx_a.conn())
        .await
        .unwrap();
    assert_eq!(seen_user_a, user_a);

    let cross_insert = sqlx::query(
        "INSERT INTO users (id, tenant_id, email, password_hash, name) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(tenant_b)
    .bind("intruder@beta.test")
    .bind("hash")
    .bind("Intruder")
    .execute(tx_a.conn())
    .await;
    assert!(
        cross_insert.is_err(),
        "RLS WITH CHECK must reject cross-tenant insert"
    );
    tx_a.rollback().await.unwrap();

    let mut tx_a_mut = TenantTx::begin(&ctx.app_pool, tenant_a).await.unwrap();
    let cross_delete = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_b)
        .execute(tx_a_mut.conn())
        .await
        .unwrap();
    assert_eq!(cross_delete.rows_affected(), 0);
    tx_a_mut.commit().await.unwrap();

    let mut tx_b = TenantTx::begin(&ctx.app_pool, tenant_b).await.unwrap();
    for table in tables {
        assert_eq!(count_visible_rows(&mut tx_b, table).await, 1);
    }
    let seen_user_b: Uuid = sqlx::query_scalar("SELECT id FROM users")
        .fetch_one(tx_b.conn())
        .await
        .unwrap();
    assert_eq!(seen_user_b, user_b);
    tx_b.commit().await.unwrap();

    for table in tables {
        let sql = format!("SELECT COUNT(*) FROM {table}");
        let no_ctx_count: i64 = sqlx::query_scalar(&sql)
            .fetch_one(&ctx.app_pool)
            .await
            .unwrap();
        assert_eq!(
            no_ctx_count, 0,
            "FORCE RLS must return 0 rows on {table} without tenant context"
        );
    }

    ctx.reset().await;
}
