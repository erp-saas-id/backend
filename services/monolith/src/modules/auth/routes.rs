use crate::{
    config::AppConfig,
    error::{AppError, ValidatedJson},
    http::{
        AuthUser, TenantContext,
        auth_extractor::{ACCESS_COOKIE_NAME, REFRESH_COOKIE_NAME},
    },
    modules::auth::{
        dto::{LoginDto, RegisterTenantDto},
        service::{AuthService, RefreshOutcome},
    },
    response::ApiResponse,
    state::AppState,
};
use axum::{
    Router,
    extract::State,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use axum_extra::extract::{
    CookieJar,
    cookie::{Cookie, SameSite},
};
use serde_json::json;

async fn register_handler(
    State(state): State<AppState>,
    ValidatedJson(dto): ValidatedJson<RegisterTenantDto>,
) -> Result<impl IntoResponse, AppError> {
    let created = AuthService::register(&state, dto).await?;
    Ok(ApiResponse::created(created, "Registrasi tenant berhasil."))
}

async fn login_handler(
    State(state): State<AppState>,
    tenant: TenantContext,
    jar: CookieJar,
    ValidatedJson(dto): ValidatedJson<LoginDto>,
) -> Result<impl IntoResponse, AppError> {
    let session = AuthService::login(&state, tenant.id, dto).await?;
    let updated_jar = attach_auth_cookies(
        jar,
        &state.config,
        session.access_token,
        session.refresh_token,
    );
    Ok((
        updated_jar,
        ApiResponse::ok_with_message(session.response, "Login berhasil."),
    ))
}

async fn refresh_token_handler(
    State(state): State<AppState>,
    tenant: TenantContext,
    jar: CookieJar,
) -> Result<Response, AppError> {
    let raw_refresh = jar
        .get(REFRESH_COOKIE_NAME)
        .map(|c| c.value().to_string())
        .ok_or_else(|| AppError::Unauthorized("Refresh token tidak ditemukan.".to_string()))?;

    match AuthService::refresh_token(&state, tenant.id, &raw_refresh).await? {
        RefreshOutcome::Success(session) => {
            let updated_jar = attach_auth_cookies(
                jar,
                &state.config,
                session.access_token,
                session.refresh_token,
            );
            Ok((
                updated_jar,
                ApiResponse::ok_with_message(session.response, "Token berhasil diperbarui."),
            )
                .into_response())
        }
        RefreshOutcome::ReuseDetected => {
            let cleared_jar = clear_auth_cookies(jar, &state.config);
            let err_res = AppError::Unauthorized(
                "Refresh token telah digunakan ulang; sesi dicabut.".to_string(),
            )
            .into_response();
            Ok((cleared_jar, err_res).into_response())
        }
    }
}

async fn logout_handler(
    State(state): State<AppState>,
    tenant: TenantContext,
    jar: CookieJar,
) -> Result<impl IntoResponse, AppError> {
    let raw_refresh = jar.get(REFRESH_COOKIE_NAME).map(|c| c.value().to_string());
    AuthService::logout(&state, tenant.id, raw_refresh.as_deref()).await?;
    let cleared_jar = clear_auth_cookies(jar, &state.config);
    Ok((
        cleared_jar,
        ApiResponse::ok_with_message(json!({ "loggedOut": true }), "Logout berhasil."),
    ))
}

async fn me_handler(
    State(state): State<AppState>,
    auth_user: AuthUser,
) -> Result<impl IntoResponse, AppError> {
    let profile = AuthService::me(&state, &auth_user).await?;
    Ok(ApiResponse::ok(profile))
}

fn attach_auth_cookies(
    jar: CookieJar,
    config: &AppConfig,
    access_token: String,
    refresh_token: String,
) -> CookieJar {
    let access_cookie = Cookie::build((ACCESS_COOKIE_NAME, access_token))
        .http_only(true)
        .secure(config.cookie_secure)
        .same_site(SameSite::Lax)
        .path("/")
        .max_age(time::Duration::seconds(config.access_token_ttl_seconds))
        .build();

    let refresh_cookie = Cookie::build((REFRESH_COOKIE_NAME, refresh_token))
        .http_only(true)
        .secure(config.cookie_secure)
        .same_site(SameSite::Lax)
        .path("/api/v1/auth")
        .max_age(time::Duration::seconds(config.refresh_token_ttl_seconds))
        .build();

    jar.add(access_cookie).add(refresh_cookie)
}

fn clear_auth_cookies(jar: CookieJar, config: &AppConfig) -> CookieJar {
    let mut access = Cookie::build((ACCESS_COOKIE_NAME, ""))
        .http_only(true)
        .secure(config.cookie_secure)
        .same_site(SameSite::Lax)
        .path("/")
        .build();
    access.make_removal();

    let mut refresh = Cookie::build((REFRESH_COOKIE_NAME, ""))
        .http_only(true)
        .secure(config.cookie_secure)
        .same_site(SameSite::Lax)
        .path("/api/v1/auth")
        .build();
    refresh.make_removal();

    jar.add(access).add(refresh)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/register", post(register_handler))
        .route("/auth/login", post(login_handler))
        .route("/auth/refresh-token", post(refresh_token_handler))
        .route("/auth/logout", post(logout_handler))
        .route("/auth/me", get(me_handler))
}
