use crate::{
    error::{ApiPath, AppError, ValidatedJson, ValidatedQuery},
    http::{AuthUser, require_all_permissions},
    modules::inventory::product::{
        dto::{CreateProductDto, ProductQuery, UpdateProductDto},
        service::ProductService,
    },
    response::{ApiResponse, PaginatedResponse, PaginationQuery},
    state::AppState,
};
use axum::{Router, extract::State, response::IntoResponse, routing::get};
use serde_json::json;
use uuid::Uuid;

async fn list_products_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedQuery(query): ValidatedQuery<ProductQuery>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["inventory:product:view"])?;
    let (page, limit, offset) = PaginationQuery {
        page: query.page,
        limit: query.limit,
    }
    .resolve()?;

    let (items, total) =
        ProductService::list(&state, auth_user.tenant_id, &query, limit, offset).await?;
    Ok(PaginatedResponse::ok(items, page, limit, total))
}

async fn create_product_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedJson(dto): ValidatedJson<CreateProductDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["inventory:product:create"])?;
    let item = ProductService::create(&state, &auth_user, dto).await?;
    Ok(ApiResponse::created(item, "Produk berhasil ditambahkan."))
}

async fn get_product_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(product_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["inventory:product:view"])?;
    let item = ProductService::get(&state, auth_user.tenant_id, product_id).await?;
    Ok(ApiResponse::ok(item))
}

async fn update_product_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(product_id): ApiPath<Uuid>,
    ValidatedJson(dto): ValidatedJson<UpdateProductDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["inventory:product:update"])?;
    let item = ProductService::update(&state, &auth_user, product_id, dto).await?;
    Ok(ApiResponse::ok_with_message(
        item,
        "Produk berhasil diperbarui.",
    ))
}

async fn delete_product_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(product_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["inventory:product:delete"])?;
    ProductService::delete(&state, &auth_user, product_id).await?;
    Ok(ApiResponse::ok_with_message(
        json!({ "id": product_id }),
        "Produk berhasil dihapus.",
    ))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/products",
            get(list_products_handler).post(create_product_handler),
        )
        .route(
            "/products/{id}",
            get(get_product_handler)
                .patch(update_product_handler)
                .delete(delete_product_handler),
        )
}
