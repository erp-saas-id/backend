use crate::{
    error::{ApiPath, AppError, ValidatedJson, ValidatedQuery},
    http::{AuthUser, require_all_permissions},
    modules::users::{
        dto::{AssignUserRolesDto, CreateUserDto, SyncUserRolesDto, UpdateUserDto},
        service::UsersService,
    },
    response::{ApiResponse, PaginatedResponse, PaginationQuery},
    state::AppState,
};
use axum::{
    Router,
    extract::State,
    response::IntoResponse,
    routing::{delete, get, post},
};
use serde_json::json;
use uuid::Uuid;

async fn list_users_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedQuery(query): ValidatedQuery<PaginationQuery>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:user:view"])?;
    let (page, limit, offset) = query.resolve()?;
    let (items, total) =
        UsersService::list_users(&state, auth_user.tenant_id, limit, offset).await?;
    Ok(PaginatedResponse::ok(items, page, limit, total))
}

async fn create_user_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedJson(dto): ValidatedJson<CreateUserDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:user:create"])?;
    let created = UsersService::create_user(&state, auth_user.tenant_id, dto).await?;
    Ok(ApiResponse::created(created, "User berhasil ditambahkan."))
}

async fn get_user_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(user_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:user:view"])?;
    let detail = UsersService::get_user(&state, auth_user.tenant_id, user_id).await?;
    Ok(ApiResponse::ok(detail))
}

async fn update_user_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(user_id): ApiPath<Uuid>,
    ValidatedJson(dto): ValidatedJson<UpdateUserDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:user:update"])?;
    let updated = UsersService::update_user(&state, auth_user.tenant_id, user_id, dto).await?;
    Ok(ApiResponse::ok_with_message(
        updated,
        "User berhasil diperbarui.",
    ))
}

async fn delete_user_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(user_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:user:delete"])?;
    UsersService::delete_user(&state, auth_user.tenant_id, user_id).await?;
    Ok(ApiResponse::ok_with_message(
        json!({ "id": user_id }),
        "User berhasil dihapus.",
    ))
}

async fn sync_user_roles_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(user_id): ApiPath<Uuid>,
    ValidatedJson(dto): ValidatedJson<SyncUserRolesDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(
        &auth_user,
        &["rbac:user_role:assign", "rbac:user_role:revoke"],
    )?;
    let updated = UsersService::sync_user_roles(&state, auth_user.tenant_id, user_id, dto).await?;
    Ok(ApiResponse::ok_with_message(
        updated,
        "Role user berhasil disinkronkan.",
    ))
}

async fn assign_user_roles_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(user_id): ApiPath<Uuid>,
    ValidatedJson(dto): ValidatedJson<AssignUserRolesDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:user_role:assign"])?;
    let updated =
        UsersService::assign_user_roles(&state, auth_user.tenant_id, user_id, dto).await?;
    Ok(ApiResponse::ok_with_message(
        updated,
        "Role berhasil ditetapkan ke user.",
    ))
}

async fn revoke_user_role_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath((user_id, role_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:user_role:revoke"])?;
    let updated =
        UsersService::revoke_user_role(&state, auth_user.tenant_id, user_id, role_id).await?;
    Ok(ApiResponse::ok_with_message(
        updated,
        "Role berhasil dicabut dari user.",
    ))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/users", get(list_users_handler).post(create_user_handler))
        .route(
            "/users/{id}",
            get(get_user_handler)
                .patch(update_user_handler)
                .delete(delete_user_handler),
        )
        .route(
            "/users/{id}/roles",
            post(assign_user_roles_handler).put(sync_user_roles_handler),
        )
        .route(
            "/users/{id}/roles/{roleId}",
            delete(revoke_user_role_handler),
        )
}
