use crate::{
    error::{AppError, ValidatedQuery},
    http::{AuthUser, require_all_permissions},
    modules::audit::{dto::AuditLogQuery, service::AuditService},
    response::{PaginatedResponse, PaginationQuery},
    state::AppState,
};
use axum::{Router, extract::State, response::IntoResponse, routing::get};

async fn list_audit_logs_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedQuery(query): ValidatedQuery<AuditLogQuery>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["audit:log:view"])?;
    let (page, limit, offset) = PaginationQuery {
        page: query.page,
        limit: query.limit,
    }
    .resolve()?;

    let (items, total) =
        AuditService::list_logs(&state, auth_user.tenant_id, &query, limit, offset).await?;
    Ok(PaginatedResponse::ok(items, page, limit, total))
}

pub fn router() -> Router<AppState> {
    Router::new().route("/audit-logs", get(list_audit_logs_handler))
}
