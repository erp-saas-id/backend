use crate::{
    error::{ApiPath, AppError, ValidatedQuery},
    http::{AuthUser, require_all_permissions},
    modules::accounting::journal::{dto::JournalQuery, service::JournalService},
    response::{ApiResponse, PaginatedResponse, PaginationQuery},
    state::AppState,
};
use axum::{Router, extract::State, response::IntoResponse, routing::get};
use uuid::Uuid;

async fn list_journal_entries_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ValidatedQuery(query): ValidatedQuery<JournalQuery>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["accounting:journal:view"])?;
    let (page, limit, offset) = PaginationQuery {
        page: query.page,
        limit: query.limit,
    }
    .resolve()?;

    let (items, total) =
        JournalService::list_entries(&state, auth_user.tenant_id, &query, limit, offset).await?;
    Ok(PaginatedResponse::ok(items, page, limit, total))
}

async fn get_journal_entry_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
    ApiPath(entry_id): ApiPath<Uuid>,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["accounting:journal:view"])?;
    let detail = JournalService::get_entry(&state, auth_user.tenant_id, entry_id).await?;
    Ok(ApiResponse::ok(detail))
}

async fn trial_balance_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
) -> Result<impl IntoResponse, AppError> {
    require_all_permissions(&auth_user, &["accounting:report:view"])?;
    let report = JournalService::trial_balance(&state, auth_user.tenant_id).await?;
    Ok(ApiResponse::ok(report))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/journal-entries", get(list_journal_entries_handler))
        .route("/journal-entries/{id}", get(get_journal_entry_handler))
        .route("/reports/trial-balance", get(trial_balance_handler))
}
