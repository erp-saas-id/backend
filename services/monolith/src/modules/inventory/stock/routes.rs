use crate::{
    error::{ApiPath, AppError, ValidatedJson, ValidatedQuery},
    http::{AuthUser, require_all_permissions},
    modules::inventory::stock::{
        dto::{CreateStockMovementDto, StockMovementQuery},
        service::StockService,
    },
    response::{ApiResponse, PaginatedResponse, PaginationQuery},
    state::AppState,
};
use axum::{
    Router,
    extract::State,
    response::IntoResponse,
    routing::{delete, get},
};
use serde_json::json;
use uuid::Uuid;

async fn list_movements_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedQuery(query): ValidatedQuery<StockMovementQuery>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["inventory:stock:view"])?;
    let (page, limit, offset) = PaginationQuery {
        page: query.page,
        limit: query.limit,
    }
    .resolve()?;

    let (items, total) =
        StockService::list(&state, auth_user.tenant_id, &query, limit, offset).await?;
    Ok(PaginatedResponse::ok(items, page, limit, total))
}

async fn create_movement_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedJson(dto): ValidatedJson<CreateStockMovementDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &[dto.movement_type.required_permission()])?;
    let item = StockService::create(&state, &auth_user, dto).await?;
    Ok(ApiResponse::created(item, "Mutasi stok berhasil dicatat."))
}

async fn delete_movement_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(movement_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["inventory:stock:adjust"])?;
    StockService::soft_delete_manual(&state, &auth_user, movement_id).await?;
    Ok(ApiResponse::ok_with_message(
        json!({ "id": movement_id }),
        "Mutasi stok manual berhasil dibatalkan.",
    ))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/stock-movements",
            get(list_movements_handler).post(create_movement_handler),
        )
        .route("/stock-movements/{id}", delete(delete_movement_handler))
}
