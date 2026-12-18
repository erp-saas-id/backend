use crate::{
    db::TenantTx,
    error::AppError,
    modules::{
        auth::password::hash_password,
        rbac::service::dedup_sorted_uuids,
        users::{
            dto::{
                AssignUserRolesDto, CreateUserDto, SyncUserRolesDto, UpdateUserDto, UserDetail,
                UserItem,
            },
            repo::UsersRepo,
        },
    },
    state::AppState,
};
use uuid::Uuid;

pub struct UsersService;

impl UsersService {
    pub async fn list_users(
        state: &AppState,
        tenant_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<UserItem>, i64), AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let res = UsersRepo::list_users(&mut tx, limit, offset).await?;
        tx.commit().await?;
        Ok(res)
    }

    pub async fn get_user(
        state: &AppState,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<UserDetail, AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let detail = UsersRepo::find_user_detail(&mut tx, user_id).await?;
        tx.commit().await?;
        Ok(detail)
    }

    pub async fn create_user(
        state: &AppState,
        tenant_id: Uuid,
        dto: CreateUserDto,
    ) -> Result<UserDetail, AppError> {
        let email = dto.email.trim().to_ascii_lowercase();
        let name = dto.name.trim().to_string();
        if name.len() < 2 {
            return Err(AppError::BadRequest(
                "Nama user minimal 2 karakter.".to_string(),
            ));
        }

        let unique_roles = dedup_sorted_uuids(&dto.role_ids);
        let password_hash = hash_password(dto.password).await?;
        let user_id = Uuid::now_v7();

        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        UsersRepo::lock_roles_belong_to_tenant(&mut tx, &unique_roles).await?;
        UsersRepo::create_user(
            &mut tx,
            user_id,
            &email,
            &password_hash,
            &name,
            &unique_roles,
        )
        .await?;
        let detail = UsersRepo::find_user_detail(&mut tx, user_id).await?;
        tx.commit().await?;
        Ok(detail)
    }

    pub async fn update_user(
        state: &AppState,
        tenant_id: Uuid,
        user_id: Uuid,
        dto: UpdateUserDto,
    ) -> Result<UserDetail, AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let (_, target_is_owner, other_owners) =
            UsersRepo::lock_owner_role_and_check_remaining(&mut tx, user_id).await?;
        let current = UsersRepo::lock_user_for_update(&mut tx, user_id).await?;

        let next_name = dto
            .name
            .as_deref()
            .map(str::trim)
            .unwrap_or(current.name.as_str());
        if next_name.len() < 2 {
            return Err(AppError::BadRequest(
                "Nama user minimal 2 karakter.".to_string(),
            ));
        }

        let next_active = dto.is_active.unwrap_or(current.is_active);
        if current.is_active && !next_active && target_is_owner && other_owners == 0 {
            return Err(AppError::Conflict(
                "Tidak dapat menonaktifkan Owner terakhir pada tenant.".to_string(),
            ));
        }

        UsersRepo::update_user(&mut tx, user_id, next_name, next_active).await?;
        let detail = UsersRepo::find_user_detail(&mut tx, user_id).await?;
        tx.commit().await?;

        state.redis.invalidate_user_auth(tenant_id, user_id).await?;
        if !next_active {
            state
                .redis
                .revoke_all_user_sessions(tenant_id, user_id)
                .await?;
        }
        Ok(detail)
    }

    pub async fn delete_user(
        state: &AppState,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<(), AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let (_, target_is_owner, other_owners) =
            UsersRepo::lock_owner_role_and_check_remaining(&mut tx, user_id).await?;
        let current = UsersRepo::lock_user_for_update(&mut tx, user_id).await?;

        if current.is_active && target_is_owner && other_owners == 0 {
            return Err(AppError::Conflict(
                "Tidak dapat menghapus Owner terakhir pada tenant.".to_string(),
            ));
        }

        UsersRepo::delete_user(&mut tx, user_id).await?;
        tx.commit().await?;

        state.redis.invalidate_user_auth(tenant_id, user_id).await?;
        state
            .redis
            .revoke_all_user_sessions(tenant_id, user_id)
            .await?;
        Ok(())
    }

    pub async fn sync_user_roles(
        state: &AppState,
        tenant_id: Uuid,
        user_id: Uuid,
        dto: SyncUserRolesDto,
    ) -> Result<UserDetail, AppError> {
        let unique_roles = dedup_sorted_uuids(&dto.role_ids);
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let (owner_rid, target_is_owner, other_owners) =
            UsersRepo::lock_owner_role_and_check_remaining(&mut tx, user_id).await?;
        UsersRepo::lock_roles_belong_to_tenant(&mut tx, &unique_roles).await?;
        let current = UsersRepo::lock_user_for_update(&mut tx, user_id).await?;

        if let Some(oid) = owner_rid
            && current.is_active
            && target_is_owner
            && !unique_roles.contains(&oid)
            && other_owners == 0
        {
            return Err(AppError::Conflict(
                "Tidak dapat mencabut role Owner terakhir pada tenant.".to_string(),
            ));
        }

        UsersRepo::replace_user_roles(&mut tx, user_id, &unique_roles).await?;
        let detail = UsersRepo::find_user_detail(&mut tx, user_id).await?;
        tx.commit().await?;

        state.redis.invalidate_user_auth(tenant_id, user_id).await?;
        Ok(detail)
    }

    pub async fn assign_user_roles(
        state: &AppState,
        tenant_id: Uuid,
        user_id: Uuid,
        dto: AssignUserRolesDto,
    ) -> Result<UserDetail, AppError> {
        let unique_roles = dedup_sorted_uuids(&dto.role_ids);
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        UsersRepo::lock_roles_belong_to_tenant(&mut tx, &unique_roles).await?;
        UsersRepo::lock_user_for_update(&mut tx, user_id).await?;
        UsersRepo::add_user_roles(&mut tx, user_id, &unique_roles).await?;
        let detail = UsersRepo::find_user_detail(&mut tx, user_id).await?;
        tx.commit().await?;

        state.redis.invalidate_user_auth(tenant_id, user_id).await?;
        Ok(detail)
    }

    pub async fn revoke_user_role(
        state: &AppState,
        tenant_id: Uuid,
        user_id: Uuid,
        role_id: Uuid,
    ) -> Result<UserDetail, AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let (owner_rid, target_is_owner, other_owners) =
            UsersRepo::lock_owner_role_and_check_remaining(&mut tx, user_id).await?;
        let current = UsersRepo::lock_user_for_update(&mut tx, user_id).await?;

        if owner_rid == Some(role_id) && current.is_active && target_is_owner && other_owners == 0 {
            return Err(AppError::Conflict(
                "Tidak dapat mencabut role Owner terakhir pada tenant.".to_string(),
            ));
        }

        let remaining_roles_count = UsersRepo::count_user_roles(&mut tx, user_id).await?;
        if remaining_roles_count <= 1 && UsersRepo::user_has_role(&mut tx, user_id, role_id).await?
        {
            return Err(AppError::Conflict(
                "User minimal harus memiliki satu role aktif.".to_string(),
            ));
        }

        let removed = UsersRepo::remove_user_role(&mut tx, user_id, role_id).await?;
        if !removed {
            return Err(AppError::NotFound(
                "Role tidak terpasang pada user ini.".to_string(),
            ));
        }

        let detail = UsersRepo::find_user_detail(&mut tx, user_id).await?;
        tx.commit().await?;

        state.redis.invalidate_user_auth(tenant_id, user_id).await?;
        Ok(detail)
    }
}
