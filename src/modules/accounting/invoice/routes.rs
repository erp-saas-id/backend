use crate::{
    error::{ApiPath, AppError, ValidatedJson, ValidatedQuery},
    http::{AuthUser, require_all_permissions},
    modules::accounting::invoice::{
        dto::{CreateInvoiceDto, InvoiceQuery},
        service::InvoiceService,
    },
    response::{ApiResponse, PaginatedResponse, PaginationQuery},
    state::AppState,
};
use axum::{
    Router,
    extract::State,
    response::IntoResponse,
    routing::{get, post},
};
use serde_json::json;
use uuid::Uuid;

async fn list_invoices_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedQuery(query): ValidatedQuery<InvoiceQuery>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["accounting:invoice:view"])?;
    let (page, limit, offset) = PaginationQuery {
        page: query.page,
        limit: query.limit,
    }
    .resolve()?;

    let (items, total) =
        InvoiceService::list(&state, auth_user.tenant_id, &query, limit, offset).await?;
    Ok(PaginatedResponse::ok(items, page, limit, total))
}

async fn create_invoice_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedJson(dto): ValidatedJson<CreateInvoiceDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["accounting:invoice:create"])?;
    let detail = InvoiceService::create(&state, &auth_user, dto).await?;
    Ok(ApiResponse::created(
        detail,
        "Invoice penjualan berhasil dibuat.",
    ))
}

async fn get_invoice_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(invoice_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["accounting:invoice:view"])?;
    let detail = InvoiceService::get(&state, auth_user.tenant_id, invoice_id).await?;
    Ok(ApiResponse::ok(detail))
}

async fn void_invoice_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(invoice_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["accounting:invoice:void"])?;
    let detail = InvoiceService::void(&state, &auth_user, invoice_id).await?;
    Ok(ApiResponse::ok_with_message(
        detail,
        "Invoice penjualan berhasil dibatalkan.",
    ))
}

async fn delete_invoice_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(invoice_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["accounting:invoice:void"])?;
    InvoiceService::soft_delete(&state, &auth_user, invoice_id).await?;
    Ok(ApiResponse::ok_with_message(
        json!({ "id": invoice_id }),
        "Invoice penjualan berhasil dihapus lunak.",
    ))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/invoices",
            get(list_invoices_handler).post(create_invoice_handler),
        )
        .route(
            "/invoices/{id}",
            get(get_invoice_handler).delete(delete_invoice_handler),
        )
        .route("/invoices/{id}/void", post(void_invoice_handler))
}
