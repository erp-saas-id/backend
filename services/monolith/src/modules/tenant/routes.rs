use crate::{
    error::{AppError, ValidatedJson},
    http::{AuthUser, require_all_permissions},
    modules::tenant::{dto::UpdateTenantDto, service::TenantService},
    response::ApiResponse,
    state::AppState,
};
use axum::{Router, extract::State, response::IntoResponse, routing::get};

async fn get_tenant_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["tenant:profile:view"])?;
    let profile = TenantService::get_profile(&state, auth_user.tenant_id).await?;
    Ok(ApiResponse::ok(profile))
}

async fn update_tenant_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedJson(dto): ValidatedJson<UpdateTenantDto>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["tenant:profile:update"])?;
    let updated = TenantService::update_profile(&state, auth_user.tenant_id, dto).await?;
    Ok(ApiResponse::ok_with_message(
        updated,
        "Profil tenant berhasil diperbarui.",
    ))
}

pub fn router() -> Router<AppState> {
    Router::new().route(
        "/tenant",
        get(get_tenant_handler).patch(update_tenant_handler),
    )
}
