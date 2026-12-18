use crate::{
    cache::{RefreshRotationResult, RefreshSessionRecord},
    db::TenantTx,
    error::AppError,
    http::AuthUser,
    modules::{
        auth::{
            dto::{
                AuthUserSummary, LoginDto, LoginResponseData, MeResponseData, RegisterTenantDto,
                RegisterTenantResult,
            },
            password::{dummy_verify_password, hash_password, verify_password},
            repo::AuthRepo,
            token::{generate_opaque_refresh_token, hash_refresh_token, issue_access_token},
        },
        rbac::repo::RbacRepo,
    },
    state::AppState,
};
use uuid::Uuid;

pub struct IssuedSession {
    pub access_token: String,
    pub refresh_token: String,
    pub response: LoginResponseData,
}

pub enum RefreshOutcome {
    Success(IssuedSession),
    ReuseDetected,
}

pub struct AuthService;

impl AuthService {
    pub async fn register(
        state: &AppState,
        dto: RegisterTenantDto,
    ) -> Result<RegisterTenantResult, AppError> {
        let tenant_name = dto.tenant_name.trim().to_string();
        let tenant_slug = dto.tenant_slug.trim().to_ascii_lowercase();
        let admin_name = dto.admin_name.trim().to_string();
        let admin_email = dto.admin_email.trim().to_ascii_lowercase();

        if tenant_name.len() < 2 || admin_name.len() < 2 {
            return Err(AppError::BadRequest(
                "Nama tenant dan nama admin minimal 2 karakter.".to_string(),
            ));
        }

        let password_hash = hash_password(dto.admin_password).await?;
        AuthRepo::register_tenant_atomic(
            &state.db,
            &tenant_name,
            &tenant_slug,
            &admin_name,
            &admin_email,
            &password_hash,
        )
        .await
    }

    pub async fn login(
        state: &AppState,
        tenant_id: Uuid,
        dto: LoginDto,
    ) -> Result<IssuedSession, AppError> {
        let email = dto.email.trim().to_ascii_lowercase();
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let user_opt = AuthRepo::find_user_for_login(&mut tx, &email).await?;
        tx.commit().await?;

        let Some(user) = user_opt else {
            dummy_verify_password(dto.password).await?;
            return Err(AppError::Unauthorized(
                "Kredensial tidak valid.".to_string(),
            ));
        };

        let valid = verify_password(dto.password, user.password_hash).await?;
        if !valid {
            return Err(AppError::Unauthorized(
                "Kredensial tidak valid.".to_string(),
            ));
        }
        if !user.is_active {
            return Err(AppError::Forbidden(
                "Akun pengguna berstatus nonaktif.".to_string(),
            ));
        }

        let auth = RbacRepo::load_user_auth_for_cache(&state.db, tenant_id, user.id)
            .await?
            .ok_or_else(|| AppError::Unauthorized("Kredensial tidak valid.".to_string()))?;
        state.redis.set_user_auth(tenant_id, user.id, &auth).await?;

        let family_id = Uuid::now_v7();
        issue_session_tokens(
            state,
            tenant_id,
            user.id,
            user.name,
            user.email,
            family_id,
            auth.roles,
            auth.permissions.into_iter().collect(),
        )
        .await
    }

    pub async fn refresh_token(
        state: &AppState,
        tenant_id: Uuid,
        raw_refresh_token: &str,
    ) -> Result<RefreshOutcome, AppError> {
        let token_hash = hash_refresh_token(raw_refresh_token);
        let rec = match state
            .redis
            .consume_refresh_for_rotation(&token_hash)
            .await?
        {
            RefreshRotationResult::Missing => {
                return Err(AppError::Unauthorized(
                    "Refresh token tidak valid atau kedaluwarsa.".to_string(),
                ));
            }
            RefreshRotationResult::Reused(old_rec) => {
                state.redis.revoke_refresh_family(old_rec.family_id).await?;
                return Ok(RefreshOutcome::ReuseDetected);
            }
            RefreshRotationResult::RotatedFrom(rec) => rec,
        };

        if rec.tenant_id != tenant_id {
            state.redis.revoke_refresh_family(rec.family_id).await?;
            return Err(AppError::Unauthorized(
                "Refresh token tidak cocok dengan konteks tenant.".to_string(),
            ));
        }

        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let profile = AuthRepo::find_user_profile(&mut tx, rec.user_id).await;
        tx.commit().await?;

        let Ok(profile) = profile else {
            state.redis.revoke_refresh_family(rec.family_id).await?;
            return Err(AppError::Unauthorized(
                "Akun pengguna tidak ditemukan.".to_string(),
            ));
        };

        let auth = RbacRepo::load_user_auth_for_cache(&state.db, tenant_id, rec.user_id).await?;
        let Some(auth) = auth.filter(|a| a.is_active) else {
            state.redis.revoke_refresh_family(rec.family_id).await?;
            return Err(AppError::Unauthorized(
                "Akun pengguna berstatus nonaktif.".to_string(),
            ));
        };

        state
            .redis
            .set_user_auth(tenant_id, rec.user_id, &auth)
            .await?;

        let session = issue_session_tokens(
            state,
            tenant_id,
            profile.id,
            profile.name,
            profile.email,
            rec.family_id,
            auth.roles,
            auth.permissions.into_iter().collect(),
        )
        .await?;
        Ok(RefreshOutcome::Success(session))
    }

    pub async fn logout(
        state: &AppState,
        tenant_id: Uuid,
        raw_refresh_token: Option<&str>,
    ) -> Result<(), AppError> {
        let Some(raw) = raw_refresh_token.filter(|s| !s.trim().is_empty()) else {
            return Ok(());
        };
        let hash = hash_refresh_token(raw);
        if let Some(rec) = state.redis.get_refresh_session(&hash).await?
            && rec.tenant_id == tenant_id
        {
            state.redis.revoke_refresh_family(rec.family_id).await?;
        }
        Ok(())
    }

    pub async fn me(state: &AppState, auth_user: &AuthUser) -> Result<MeResponseData, AppError> {
        let mut tx = TenantTx::begin(&state.db, auth_user.tenant_id).await?;
        let profile = AuthRepo::find_user_profile(&mut tx, auth_user.user_id).await?;
        tx.commit().await?;

        let mut permissions: Vec<String> = auth_user.permissions.iter().cloned().collect();
        permissions.sort();

        Ok(MeResponseData {
            id: profile.id,
            name: profile.name,
            email: profile.email,
            is_active: profile.is_active,
            tenant_id: auth_user.tenant_id,
            tenant_slug: auth_user.tenant_slug.clone(),
            roles: auth_user.roles.clone(),
            permissions,
        })
    }
}

#[allow(clippy::too_many_arguments)]
async fn issue_session_tokens(
    state: &AppState,
    tenant_id: Uuid,
    user_id: Uuid,
    name: String,
    email: String,
    family_id: Uuid,
    roles: Vec<String>,
    mut permissions: Vec<String>,
) -> Result<IssuedSession, AppError> {
    permissions.sort();
    let access_token = issue_access_token(user_id, tenant_id, &state.config)?;
    let (refresh_token, refresh_hash) = generate_opaque_refresh_token();

    state
        .redis
        .store_refresh_token(
            &refresh_hash,
            &RefreshSessionRecord {
                user_id,
                tenant_id,
                family_id,
            },
            state.config.refresh_token_ttl_seconds,
        )
        .await?;

    Ok(IssuedSession {
        access_token,
        refresh_token,
        response: LoginResponseData {
            user: AuthUserSummary {
                id: user_id,
                name,
                email,
                roles,
                permissions,
            },
        },
    })
}
