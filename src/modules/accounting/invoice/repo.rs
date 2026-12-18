use crate::{
    db::TenantTx,
    error::AppError,
    modules::accounting::invoice::dto::{
        InvoiceDetail, InvoiceItemDetail, InvoiceItemJoinedRow, InvoiceQuery, InvoiceRow,
    },
};
use std::collections::HashMap;
use uuid::Uuid;

pub struct NewInvoiceItemRow {
    pub product_id: Uuid,
    pub warehouse_id: Uuid,
    pub quantity: i32,
    pub unit_price: i64,
    pub subtotal: i64,
}

pub struct InvoiceRepo;

impl InvoiceRepo {
    pub async fn list(
        tx: &mut TenantTx<'_>,
        query: &InvoiceQuery,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<InvoiceDetail>, i64), AppError> {
        let status_filter = query.status.as_deref().map(str::trim);
        let payment_filter = query.payment_method.map(|p| p.as_str());

        let total: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM invoices \
             WHERE deleted_at IS NULL \
               AND ($1::text IS NULL OR status = $1) \
               AND ($2::text IS NULL OR payment_method = $2)",
        )
        .bind(status_filter)
        .bind(payment_filter)
        .fetch_one(tx.conn())
        .await?;

        let rows: Vec<InvoiceRow> = sqlx::query_as(
            "SELECT id, invoice_number, customer_name, payment_method, status, total_amount, \
                    notes, issued_at, voided_at, created_by, created_at, updated_at \
             FROM invoices \
             WHERE deleted_at IS NULL \
               AND ($1::text IS NULL OR status = $1) \
               AND ($2::text IS NULL OR payment_method = $2) \
             ORDER BY issued_at DESC, created_at DESC LIMIT $3 OFFSET $4",
        )
        .bind(status_filter)
        .bind(payment_filter)
        .bind(limit)
        .bind(offset)
        .fetch_all(tx.conn())
        .await?;

        let ids: Vec<Uuid> = rows.iter().map(|i| i.id).collect();
        let mut items_map = fetch_items_by_invoice_ids(tx, &ids).await?;

        let list = rows
            .into_iter()
            .map(|inv| InvoiceDetail {
                items: items_map.remove(&inv.id).unwrap_or_default(),
                id: inv.id,
                invoice_number: inv.invoice_number,
                customer_name: inv.customer_name,
                payment_method: inv.payment_method,
                status: inv.status,
                total_amount: inv.total_amount,
                notes: inv.notes,
                issued_at: inv.issued_at,
                voided_at: inv.voided_at,
                created_by: inv.created_by,
                created_at: inv.created_at,
                updated_at: inv.updated_at,
            })
            .collect();

        Ok((list, total))
    }

    pub async fn find_by_id(
        tx: &mut TenantTx<'_>,
        invoice_id: Uuid,
    ) -> Result<InvoiceDetail, AppError> {
        let row: Option<InvoiceRow> = sqlx::query_as(
            "SELECT id, invoice_number, customer_name, payment_method, status, total_amount, \
                    notes, issued_at, voided_at, created_by, created_at, updated_at \
             FROM invoices WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(invoice_id)
        .fetch_optional(tx.conn())
        .await?;

        let inv = row.ok_or_else(|| AppError::NotFound("Invoice tidak ditemukan.".to_string()))?;
        let mut items_map = fetch_items_by_invoice_ids(tx, &[inv.id]).await?;

        Ok(InvoiceDetail {
            items: items_map.remove(&inv.id).unwrap_or_default(),
            id: inv.id,
            invoice_number: inv.invoice_number,
            customer_name: inv.customer_name,
            payment_method: inv.payment_method,
            status: inv.status,
            total_amount: inv.total_amount,
            notes: inv.notes,
            issued_at: inv.issued_at,
            voided_at: inv.voided_at,
            created_by: inv.created_by,
            created_at: inv.created_at,
            updated_at: inv.updated_at,
        })
    }

    pub async fn lock_active_for_update(
        tx: &mut TenantTx<'_>,
        invoice_id: Uuid,
    ) -> Result<InvoiceRow, AppError> {
        let row: Option<InvoiceRow> = sqlx::query_as(
            "SELECT id, invoice_number, customer_name, payment_method, status, total_amount, \
                    notes, issued_at, voided_at, created_by, created_at, updated_at \
             FROM invoices WHERE id = $1 AND deleted_at IS NULL FOR UPDATE",
        )
        .bind(invoice_id)
        .fetch_optional(tx.conn())
        .await?;

        row.ok_or_else(|| AppError::NotFound("Invoice tidak ditemukan.".to_string()))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn insert_invoice_and_items(
        tx: &mut TenantTx<'_>,
        invoice_id: Uuid,
        invoice_number: &str,
        customer_name: &str,
        payment_method: &str,
        total_amount: i64,
        notes: &str,
        created_by: Uuid,
        items: &[NewInvoiceItemRow],
    ) -> Result<(), AppError> {
        let tenant_id = tx.tenant_id();
        sqlx::query(
            "INSERT INTO invoices (id, tenant_id, invoice_number, customer_name, payment_method, \
                 status, total_amount, notes, created_by) \
             VALUES ($1, $2, $3, $4, $5, 'issued', $6, $7, $8)",
        )
        .bind(invoice_id)
        .bind(tenant_id)
        .bind(invoice_number)
        .bind(customer_name)
        .bind(payment_method)
        .bind(total_amount)
        .bind(notes)
        .bind(created_by)
        .execute(tx.conn())
        .await?;

        for item in items {
            sqlx::query(
                "INSERT INTO invoice_items (id, tenant_id, invoice_id, product_id, warehouse_id, \
                     quantity, unit_price, subtotal) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(Uuid::now_v7())
            .bind(tenant_id)
            .bind(invoice_id)
            .bind(item.product_id)
            .bind(item.warehouse_id)
            .bind(item.quantity)
            .bind(item.unit_price)
            .bind(item.subtotal)
            .execute(tx.conn())
            .await?;
        }
        Ok(())
    }

    pub async fn mark_voided(tx: &mut TenantTx<'_>, invoice_id: Uuid) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE invoices SET status = 'voided', voided_at = now(), updated_at = now() \
             WHERE id = $1",
        )
        .bind(invoice_id)
        .execute(tx.conn())
        .await?;
        Ok(())
    }

    pub async fn soft_delete(tx: &mut TenantTx<'_>, invoice_id: Uuid) -> Result<(), AppError> {
        sqlx::query("UPDATE invoices SET deleted_at = now(), updated_at = now() WHERE id = $1")
            .bind(invoice_id)
            .execute(tx.conn())
            .await?;
        Ok(())
    }
}

async fn fetch_items_by_invoice_ids(
    tx: &mut TenantTx<'_>,
    invoice_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<InvoiceItemDetail>>, AppError> {
    let mut map: HashMap<Uuid, Vec<InvoiceItemDetail>> = HashMap::new();
    if invoice_ids.is_empty() {
        return Ok(map);
    }

    let rows: Vec<InvoiceItemJoinedRow> = sqlx::query_as(
        "SELECT ii.invoice_id, ii.id, ii.product_id, p.sku AS product_sku, p.name AS product_name, \
                ii.warehouse_id, w.code AS warehouse_code, ii.quantity, ii.unit_price, ii.subtotal \
         FROM invoice_items ii \
         INNER JOIN products p ON p.id = ii.product_id \
         INNER JOIN warehouses w ON w.id = ii.warehouse_id \
         WHERE ii.invoice_id = ANY($1) \
         ORDER BY ii.created_at ASC, p.sku ASC",
    )
    .bind(invoice_ids)
    .fetch_all(tx.conn())
    .await?;

    for row in rows {
        map.entry(row.invoice_id)
            .or_default()
            .push(InvoiceItemDetail {
                id: row.id,
                product_id: row.product_id,
                product_sku: row.product_sku,
                product_name: row.product_name,
                warehouse_id: row.warehouse_id,
                warehouse_code: row.warehouse_code,
                quantity: row.quantity,
                unit_price: row.unit_price,
                subtotal: row.subtotal,
            });
    }
    Ok(map)
}
