use crate::{
    db::TenantTx,
    error::AppError,
    http::AuthUser,
    modules::{
        accounting::{
            account::repo::AccountRepo,
            invoice::{
                dto::{CreateInvoiceDto, InvoiceDetail, InvoiceQuery, PaymentMethod},
                repo::{InvoiceRepo, NewInvoiceItemRow},
            },
            journal::{dto::NewJournalLine, repo::JournalRepo, service::validate_balanced_lines},
        },
        audit::repo::AuditRepo,
        inventory::{
            product::repo::ProductRepo, stock::repo::StockRepo, warehouse::repo::WarehouseRepo,
        },
    },
    state::AppState,
};
use serde_json::json;
use uuid::Uuid;

pub struct InvoiceService;

impl InvoiceService {
    pub async fn list(
        state: &AppState,
        tenant_id: Uuid,
        query: &InvoiceQuery,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<InvoiceDetail>, i64), AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let res = InvoiceRepo::list(&mut tx, query, limit, offset).await?;
        tx.commit().await?;
        Ok(res)
    }

    pub async fn get(
        state: &AppState,
        tenant_id: Uuid,
        invoice_id: Uuid,
    ) -> Result<InvoiceDetail, AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let detail = InvoiceRepo::find_by_id(&mut tx, invoice_id).await?;
        tx.commit().await?;
        Ok(detail)
    }

    pub async fn create(
        state: &AppState,
        auth_user: &AuthUser,
        dto: CreateInvoiceDto,
    ) -> Result<InvoiceDetail, AppError> {
        let customer_name = dto.customer_name.trim().to_string();
        if customer_name.len() < 2 {
            return Err(AppError::BadRequest(
                "Nama pelanggan minimal 2 karakter.".to_string(),
            ));
        }

        let invoice_id = Uuid::now_v7();
        let invoice_number = resolve_invoice_number(dto.invoice_number.as_deref(), invoice_id);
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;

        let (prepared_items, total_amount) = prepare_invoice_items(&mut tx, &dto).await?;
        let deltas: Vec<(Uuid, Uuid, i32)> = prepared_items
            .iter()
            .map(|i| (i.warehouse_id, i.product_id, -i.quantity))
            .collect();
        StockRepo::apply_stock_deltas(&mut tx, &deltas).await?;

        InvoiceRepo::insert_invoice_and_items(
            &mut tx,
            invoice_id,
            &invoice_number,
            &customer_name,
            dto.payment_method.as_str(),
            total_amount,
            dto.notes.trim(),
            auth_user.user_id,
            &prepared_items,
        )
        .await?;

        record_invoice_stock_movements(
            &mut tx,
            invoice_id,
            &invoice_number,
            auth_user.user_id,
            &prepared_items,
        )
        .await?;

        let debit_code = dto.payment_method.debit_account_code();
        record_double_entry(
            &mut tx,
            invoice_id,
            &format!("JRN-{invoice_number}"),
            "invoice",
            &format!("Penjualan invoice {invoice_number}"),
            debit_code,
            "4001",
            total_amount,
            auth_user.user_id,
        )
        .await?;

        AuditRepo::record(
            &mut tx,
            Some(auth_user.user_id),
            "invoice",
            Some(invoice_id),
            "invoice.created",
            auth_user.request_id.as_deref(),
            json!({
                "invoiceNumber": invoice_number,
                "paymentMethod": dto.payment_method.as_str(),
                "totalAmount": total_amount
            }),
        )
        .await?;

        let detail = InvoiceRepo::find_by_id(&mut tx, invoice_id).await?;
        tx.commit().await?;
        Ok(detail)
    }

    pub async fn void(
        state: &AppState,
        auth_user: &AuthUser,
        invoice_id: Uuid,
    ) -> Result<InvoiceDetail, AppError> {
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;
        let current = InvoiceRepo::lock_active_for_update(&mut tx, invoice_id).await?;
        if current.status == "voided" {
            return Err(AppError::Conflict(
                "Invoice sudah dibatalkan sebelumnya.".to_string(),
            ));
        }

        let detail_before = InvoiceRepo::find_by_id(&mut tx, invoice_id).await?;
        InvoiceRepo::mark_voided(&mut tx, invoice_id).await?;

        let restore_deltas: Vec<(Uuid, Uuid, i32)> = detail_before
            .items
            .iter()
            .map(|i| (i.warehouse_id, i.product_id, i.quantity))
            .collect();
        StockRepo::apply_stock_deltas(&mut tx, &restore_deltas).await?;

        for item in &detail_before.items {
            StockRepo::insert_movement(
                &mut tx,
                item.product_id,
                None,
                Some(item.warehouse_id),
                "in",
                item.quantity,
                Some("invoice_void"),
                Some(invoice_id),
                &format!("Pengembalian stok void invoice {}", current.invoice_number),
                auth_user.user_id,
            )
            .await?;
        }

        let credit_code = match current.payment_method.as_str() {
            "credit" => PaymentMethod::Credit.debit_account_code(),
            _ => PaymentMethod::Cash.debit_account_code(),
        };
        record_double_entry(
            &mut tx,
            invoice_id,
            &format!("JRN-VOID-{}", current.invoice_number),
            "invoice_void",
            &format!("Jurnal pembalik void invoice {}", current.invoice_number),
            "4001",
            credit_code,
            current.total_amount,
            auth_user.user_id,
        )
        .await?;

        AuditRepo::record(
            &mut tx,
            Some(auth_user.user_id),
            "invoice",
            Some(invoice_id),
            "invoice.voided",
            auth_user.request_id.as_deref(),
            json!({ "invoiceNumber": current.invoice_number, "totalAmount": current.total_amount }),
        )
        .await?;

        let detail = InvoiceRepo::find_by_id(&mut tx, invoice_id).await?;
        tx.commit().await?;
        Ok(detail)
    }

    pub async fn soft_delete(
        state: &AppState,
        auth_user: &AuthUser,
        invoice_id: Uuid,
    ) -> Result<(), AppError> {
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;
        let current = InvoiceRepo::lock_active_for_update(&mut tx, invoice_id).await?;
        if current.status != "voided" {
            return Err(AppError::Conflict(
                "Invoice aktif wajib dibatalkan (void) terlebih dahulu sebelum dihapus."
                    .to_string(),
            ));
        }

        InvoiceRepo::soft_delete(&mut tx, invoice_id).await?;
        AuditRepo::record(
            &mut tx,
            Some(auth_user.user_id),
            "invoice",
            Some(invoice_id),
            "invoice.deleted",
            auth_user.request_id.as_deref(),
            json!({ "invoiceNumber": current.invoice_number }),
        )
        .await?;

        tx.commit().await?;
        Ok(())
    }
}

fn resolve_invoice_number(raw: Option<&str>, invoice_id: Uuid) -> String {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            let short = &invoice_id.simple().to_string()[..12].to_ascii_uppercase();
            format!("INV-{short}")
        })
}

async fn prepare_invoice_items(
    tx: &mut TenantTx<'_>,
    dto: &CreateInvoiceDto,
) -> Result<(Vec<NewInvoiceItemRow>, i64), AppError> {
    let mut prepared = Vec::with_capacity(dto.items.len());
    let mut total_amount: i64 = 0;

    for item in &dto.items {
        let product = ProductRepo::find_by_id(tx, item.product_id).await?;
        if !product.is_active {
            return Err(AppError::Conflict("Produk berstatus nonaktif.".to_string()));
        }
        let warehouse = WarehouseRepo::find_by_id(tx, item.warehouse_id).await?;
        if !warehouse.is_active {
            return Err(AppError::Conflict("Gudang berstatus nonaktif.".to_string()));
        }

        let unit_price = item.unit_price.unwrap_or(product.selling_price);
        let subtotal = unit_price
            .checked_mul(i64::from(item.quantity))
            .ok_or_else(|| AppError::BadRequest("Subtotal item melebihi batas.".to_string()))?;
        total_amount = total_amount
            .checked_add(subtotal)
            .ok_or_else(|| AppError::BadRequest("Total invoice melebihi batas.".to_string()))?;

        prepared.push(NewInvoiceItemRow {
            product_id: item.product_id,
            warehouse_id: item.warehouse_id,
            quantity: item.quantity,
            unit_price,
            subtotal,
        });
    }

    if total_amount <= 0 {
        return Err(AppError::BadRequest(
            "Total nominal invoice wajib lebih besar dari nol.".to_string(),
        ));
    }

    Ok((prepared, total_amount))
}

async fn record_invoice_stock_movements(
    tx: &mut TenantTx<'_>,
    invoice_id: Uuid,
    invoice_number: &str,
    actor_id: Uuid,
    items: &[NewInvoiceItemRow],
) -> Result<(), AppError> {
    for item in items {
        StockRepo::insert_movement(
            tx,
            item.product_id,
            Some(item.warehouse_id),
            None,
            "out",
            item.quantity,
            Some("invoice"),
            Some(invoice_id),
            &format!("Penjualan invoice {invoice_number}"),
            actor_id,
        )
        .await?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn record_double_entry(
    tx: &mut TenantTx<'_>,
    invoice_id: Uuid,
    entry_number: &str,
    reference_type: &str,
    description: &str,
    debit_code: &str,
    credit_code: &str,
    amount: i64,
    actor_id: Uuid,
) -> Result<(), AppError> {
    let debit_acc = AccountRepo::find_by_code(tx, debit_code).await?;
    let credit_acc = AccountRepo::find_by_code(tx, credit_code).await?;

    let lines = vec![
        NewJournalLine {
            account_id: debit_acc.id,
            debit: amount,
            credit: 0,
            description: format!("Debit {}", debit_acc.name),
        },
        NewJournalLine {
            account_id: credit_acc.id,
            debit: 0,
            credit: amount,
            description: format!("Kredit {}", credit_acc.name),
        },
    ];
    validate_balanced_lines(&lines)?;

    JournalRepo::create_entry(
        tx,
        entry_number,
        reference_type,
        Some(invoice_id),
        description,
        actor_id,
        &lines,
    )
    .await?;
    Ok(())
}
