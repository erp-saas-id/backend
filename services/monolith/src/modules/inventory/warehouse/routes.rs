use crate::{
    error::{ApiPath, AppError, ValidatedJson, ValidatedQuery},
    http::{AuthUser, require_all_permissions},
    modules::inventory::warehouse::{
        dto::{CreateWarehouseDto, UpdateWarehouseDto},
        service::WarehouseService,
    },
    response::{ApiResponse, PaginatedResponse, PaginationQuery},
    state::AppState,
};
use axum::{Router, extract::State, response::IntoResponse, routing::get};
use serde_json::json;
use uuid::Uuid;

async fn list_warehouses_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedQuery(query): ValidatedQuery<PaginationQuery>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["inventory:warehouse:view"])?;
    let (page, limit, offset) = query.resolve()?;
    let (items, total) = WarehouseService::list(&state, auth_user.tenant_id, limit, offset).await?;
    Ok(PaginatedResponse::ok(items, page, limit, total))
}

async fn create_warehouse_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedJson(dto): ValidatedJson<CreateWarehouseDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["inventory:warehouse:create"])?;
    let item = WarehouseService::create(&state, &auth_user, dto).await?;
    Ok(ApiResponse::created(item, "Gudang berhasil ditambahkan."))
}

async fn get_warehouse_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(warehouse_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["inventory:warehouse:view"])?;
    let item = WarehouseService::get(&state, auth_user.tenant_id, warehouse_id).await?;
    Ok(ApiResponse::ok(item))
}

async fn update_warehouse_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(warehouse_id): ApiPath<Uuid>,
    ValidatedJson(dto): ValidatedJson<UpdateWarehouseDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["inventory:warehouse:update"])?;
    let item = WarehouseService::update(&state, &auth_user, warehouse_id, dto).await?;
    Ok(ApiResponse::ok_with_message(
        item,
        "Gudang berhasil diperbarui.",
    ))
}

async fn delete_warehouse_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(warehouse_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["inventory:warehouse:delete"])?;
    WarehouseService::delete(&state, &auth_user, warehouse_id).await?;
    Ok(ApiResponse::ok_with_message(
        json!({ "id": warehouse_id }),
        "Gudang berhasil dihapus.",
    ))
}

async fn list_warehouse_stocks_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(warehouse_id): ApiPath<Uuid>,
    ValidatedQuery(query): ValidatedQuery<PaginationQuery>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["inventory:stock:view"])?;
    let (page, limit, offset) = query.resolve()?;
    let (items, total) =
        WarehouseService::list_stocks(&state, auth_user.tenant_id, warehouse_id, limit, offset)
            .await?;
    Ok(PaginatedResponse::ok(items, page, limit, total))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/warehouses",
            get(list_warehouses_handler).post(create_warehouse_handler),
        )
        .route(
            "/warehouses/{id}",
            get(get_warehouse_handler)
                .patch(update_warehouse_handler)
                .delete(delete_warehouse_handler),
        )
        .route(
            "/warehouses/{warehouseId}/stocks",
            get(list_warehouse_stocks_handler),
        )
}
