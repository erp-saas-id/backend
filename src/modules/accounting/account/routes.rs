use crate::{
    error::{ApiPath, AppError, ValidatedJson, ValidatedQuery},
    http::{AuthUser, require_all_permissions},
    modules::accounting::account::{
        dto::{AccountQuery, CreateAccountDto, UpdateAccountDto},
        service::AccountService,
    },
    response::{ApiResponse, PaginatedResponse, PaginationQuery},
    state::AppState,
};
use axum::{Router, extract::State, response::IntoResponse, routing::get};
use serde_json::json;
use uuid::Uuid;

async fn list_accounts_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedQuery(query): ValidatedQuery<AccountQuery>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["accounting:account:view"])?;
    let (page, limit, offset) = PaginationQuery {
        page: query.page,
        limit: query.limit,
    }
    .resolve()?;

    let (items, total) =
        AccountService::list(&state, auth_user.tenant_id, &query, limit, offset).await?;
    Ok(PaginatedResponse::ok(items, page, limit, total))
}

async fn create_account_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedJson(dto): ValidatedJson<CreateAccountDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["accounting:account:create"])?;
    let item = AccountService::create(&state, &auth_user, dto).await?;
    Ok(ApiResponse::created(item, "Akun COA berhasil ditambahkan."))
}

async fn get_account_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(account_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["accounting:account:view"])?;
    let item = AccountService::get(&state, auth_user.tenant_id, account_id).await?;
    Ok(ApiResponse::ok(item))
}

async fn update_account_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(account_id): ApiPath<Uuid>,
    ValidatedJson(dto): ValidatedJson<UpdateAccountDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["accounting:account:update"])?;
    let item = AccountService::update(&state, &auth_user, account_id, dto).await?;
    Ok(ApiResponse::ok_with_message(
        item,
        "Akun COA berhasil diperbarui.",
    ))
}

async fn delete_account_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(account_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["accounting:account:delete"])?;
    AccountService::delete(&state, &auth_user, account_id).await?;
    Ok(ApiResponse::ok_with_message(
        json!({ "id": account_id }),
        "Akun COA berhasil dihapus.",
    ))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/accounts",
            get(list_accounts_handler).post(create_account_handler),
        )
        .route(
            "/accounts/{id}",
            get(get_account_handler)
                .patch(update_account_handler)
                .delete(delete_account_handler),
        )
}
