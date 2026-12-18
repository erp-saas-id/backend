pub mod cache;
pub mod config;
pub mod db;
pub mod error;
pub mod http;
pub mod modules;
pub mod response;
pub mod state;

use crate::{
    error::AppError,
    http::middleware::{
        UuidV7RequestId, X_REQUEST_ID, cors_layer, error_envelope_middleware, frame_options_header,
        nosniff_header, referrer_policy_header, timeout_layer,
    },
    modules::{accounting, audit, auth, inventory, rbac, tenant, users},
    response::ApiResponse,
};
use axum::{Router, extract::State, middleware, response::IntoResponse, routing::get};
use serde::Serialize;
use tower::ServiceBuilder;
use tower_http::{
    request_id::{PropagateRequestIdLayer, SetRequestIdLayer},
    trace::TraceLayer,
};

pub use config::AppConfig;
pub use state::AppState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HealthStatus {
    status: &'static str,
    database: &'static str,
    redis: &'static str,
}

async fn health_handler(State(state): State<AppState>) -> Result<impl IntoResponse, AppError> {
    sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(&state.db)
        .await
        .map_err(|err| AppError::Internal(format!("database healthcheck failed: {err}")))?;

    state.redis.ping().await?;

    Ok(ApiResponse::ok(HealthStatus {
        status: "ok",
        database: "up",
        redis: "up",
    }))
}

async fn not_found_fallback() -> AppError {
    AppError::NotFound("Endpoint tidak ditemukan.".to_string())
}

pub fn build_router(state: AppState) -> Router {
    build_router_with_extra(state, None)
}

pub fn build_router_with_extra(state: AppState, extra_v1: Option<Router<AppState>>) -> Router {
    let mut api_v1 = Router::new()
        .route("/health", get(health_handler))
        .merge(auth::routes::router())
        .merge(tenant::routes::router())
        .merge(rbac::routes::router())
        .merge(users::routes::router())
        .merge(inventory::router())
        .merge(accounting::router())
        .merge(audit::routes::router());

    if let Some(extra) = extra_v1 {
        api_v1 = api_v1.merge(extra);
    }
    let api_v1 = api_v1.with_state(state.clone());

    Router::new()
        .nest("/api/v1", api_v1)
        .fallback(not_found_fallback)
        .layer(
            ServiceBuilder::new()
                .layer(SetRequestIdLayer::new(
                    X_REQUEST_ID.clone(),
                    UuidV7RequestId,
                ))
                .layer(PropagateRequestIdLayer::new(X_REQUEST_ID.clone()))
                .layer(TraceLayer::new_for_http())
                .layer(nosniff_header())
                .layer(frame_options_header())
                .layer(referrer_policy_header())
                .layer(cors_layer(&state.config))
                .layer(middleware::from_fn(error_envelope_middleware))
                .layer(timeout_layer()),
        )
}
