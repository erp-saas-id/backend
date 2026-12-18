use crate::{
    error::{ApiPath, AppError, ValidatedJson, ValidatedQuery},
    http::{AuthUser, require_all_permissions},
    modules::rbac::{
        dto::{AssignRolePermissionsDto, CreateRoleDto, SyncRolePermissionsDto, UpdateRoleDto},
        service::RbacService,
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

async fn list_permissions_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:permission:view"])?;
    let items = RbacService::list_permissions(&state).await?;
    Ok(ApiResponse::ok(items))
}

async fn list_roles_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedQuery(query): ValidatedQuery<PaginationQuery>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:role:view"])?;
    let (page, limit, offset) = query.resolve()?;
    let (items, total) =
        RbacService::list_roles(&state, auth_user.tenant_id, limit, offset).await?;
    Ok(PaginatedResponse::ok(items, page, limit, total))
}

async fn create_role_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedJson(dto): ValidatedJson<CreateRoleDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:role:create"])?;
    let created = RbacService::create_role(&state, auth_user.tenant_id, dto).await?;
    Ok(ApiResponse::created(created, "Role berhasil dibuat."))
}

async fn get_role_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(role_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:role:view"])?;
    let detail = RbacService::get_role(&state, auth_user.tenant_id, role_id).await?;
    Ok(ApiResponse::ok(detail))
}

async fn update_role_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(role_id): ApiPath<Uuid>,
    ValidatedJson(dto): ValidatedJson<UpdateRoleDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:role:update"])?;
    let updated = RbacService::update_role(&state, auth_user.tenant_id, role_id, dto).await?;
    Ok(ApiResponse::ok_with_message(
        updated,
        "Role berhasil diperbarui.",
    ))
}

async fn delete_role_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(role_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:role:delete"])?;
    RbacService::delete_role(&state, auth_user.tenant_id, role_id).await?;
    Ok(ApiResponse::ok_with_message(
        json!({ "id": role_id }),
        "Role berhasil dihapus.",
    ))
}

async fn sync_role_permissions_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(role_id): ApiPath<Uuid>,
    ValidatedJson(dto): ValidatedJson<SyncRolePermissionsDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(
        &auth_user,
        &["rbac:role_permission:assign", "rbac:role_permission:revoke"],
    )?;
    let updated =
        RbacService::sync_role_permissions(&state, auth_user.tenant_id, role_id, dto).await?;
    Ok(ApiResponse::ok_with_message(
        updated,
        "Permission role berhasil disinkronkan.",
    ))
}

async fn assign_role_permissions_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(role_id): ApiPath<Uuid>,
    ValidatedJson(dto): ValidatedJson<AssignRolePermissionsDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:role_permission:assign"])?;
    let updated =
        RbacService::assign_role_permissions(&state, auth_user.tenant_id, role_id, dto).await?;
    Ok(ApiResponse::ok_with_message(
        updated,
        "Permission berhasil ditambahkan ke role.",
    ))
}

async fn revoke_role_permission_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath((role_id, permission_id)): ApiPath<(Uuid, Uuid)>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["rbac:role_permission:revoke"])?;
    let updated =
        RbacService::revoke_role_permission(&state, auth_user.tenant_id, role_id, permission_id)
            .await?;
    Ok(ApiResponse::ok_with_message(
        updated,
        "Permission berhasil dicabut dari role.",
    ))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/permissions", get(list_permissions_handler))
        .route("/roles", get(list_roles_handler).post(create_role_handler))
        .route(
            "/roles/{id}",
            get(get_role_handler)
                .patch(update_role_handler)
                .delete(delete_role_handler),
        )
        .route(
            "/roles/{id}/permissions",
            post(assign_role_permissions_handler).put(sync_role_permissions_handler),
        )
        .route(
            "/roles/{id}/permissions/{permissionId}",
            delete(revoke_role_permission_handler),
        )
}
