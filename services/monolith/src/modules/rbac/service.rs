use crate::{
    db::TenantTx,
    error::AppError,
    modules::rbac::{
        catalog::OWNER_PROTECTED_RBAC_PERMISSIONS,
        dto::{
            AssignRolePermissionsDto, CreateRoleDto, PermissionItem, RoleDetail,
            SyncRolePermissionsDto, UpdateRoleDto,
        },
        repo::RbacRepo,
    },
    state::AppState,
};
use std::collections::HashSet;
use uuid::Uuid;

pub struct RbacService;

impl RbacService {
    pub async fn list_permissions(state: &AppState) -> Result<Vec<PermissionItem>, AppError> {
        RbacRepo::list_permissions(&state.db).await
    }

    pub async fn list_roles(
        state: &AppState,
        tenant_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<RoleDetail>, i64), AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let res = RbacRepo::list_roles(&mut tx, limit, offset).await?;
        tx.commit().await?;
        Ok(res)
    }

    pub async fn get_role(
        state: &AppState,
        tenant_id: Uuid,
        role_id: Uuid,
    ) -> Result<RoleDetail, AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let detail = RbacRepo::find_role_detail(&mut tx, role_id).await?;
        tx.commit().await?;
        Ok(detail)
    }

    pub async fn create_role(
        state: &AppState,
        tenant_id: Uuid,
        dto: CreateRoleDto,
    ) -> Result<RoleDetail, AppError> {
        let name = dto.name.trim().to_string();
        if name.len() < 2 {
            return Err(AppError::BadRequest(
                "Nama role minimal 2 karakter.".to_string(),
            ));
        }
        let unique_perms = dedup_sorted_uuids(&dto.permission_ids);
        let role_id = Uuid::now_v7();

        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        RbacRepo::resolve_permissions_by_ids(&mut tx, &unique_perms).await?;
        RbacRepo::create_role(
            &mut tx,
            role_id,
            &name,
            dto.description.trim(),
            &unique_perms,
        )
        .await?;
        let detail = RbacRepo::find_role_detail(&mut tx, role_id).await?;
        tx.commit().await?;
        Ok(detail)
    }

    pub async fn update_role(
        state: &AppState,
        tenant_id: Uuid,
        role_id: Uuid,
        dto: UpdateRoleDto,
    ) -> Result<RoleDetail, AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let current = RbacRepo::lock_role_for_update(&mut tx, role_id).await?;
        let next_name = dto
            .name
            .as_deref()
            .map(str::trim)
            .unwrap_or(current.name.as_str());

        if next_name.len() < 2 {
            return Err(AppError::BadRequest(
                "Nama role minimal 2 karakter.".to_string(),
            ));
        }
        if current.is_system && next_name != current.name {
            return Err(AppError::Conflict(
                "Role sistem tidak dapat diubah namanya.".to_string(),
            ));
        }

        let next_desc = dto
            .description
            .as_deref()
            .map(str::trim)
            .unwrap_or(current.description.as_str());

        RbacRepo::update_role(&mut tx, role_id, next_name, next_desc).await?;
        let detail = RbacRepo::find_role_detail(&mut tx, role_id).await?;
        let affected_users = RbacRepo::list_user_ids_by_role(&mut tx, role_id).await?;
        tx.commit().await?;

        state
            .redis
            .invalidate_users_auth(tenant_id, &affected_users)
            .await?;
        Ok(detail)
    }

    pub async fn delete_role(
        state: &AppState,
        tenant_id: Uuid,
        role_id: Uuid,
    ) -> Result<(), AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let current = RbacRepo::lock_role_for_update(&mut tx, role_id).await?;
        if current.is_system {
            return Err(AppError::Conflict(
                "Role sistem bawaan tidak dapat dihapus.".to_string(),
            ));
        }
        let affected_users = RbacRepo::list_user_ids_by_role(&mut tx, role_id).await?;
        RbacRepo::delete_role(&mut tx, role_id).await?;
        tx.commit().await?;

        state
            .redis
            .invalidate_users_auth(tenant_id, &affected_users)
            .await?;
        Ok(())
    }

    pub async fn sync_role_permissions(
        state: &AppState,
        tenant_id: Uuid,
        role_id: Uuid,
        dto: SyncRolePermissionsDto,
    ) -> Result<RoleDetail, AppError> {
        let unique_perms = dedup_sorted_uuids(&dto.permission_ids);
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let role = RbacRepo::lock_role_for_update(&mut tx, role_id).await?;
        let resolved = RbacRepo::resolve_permissions_by_ids(&mut tx, &unique_perms).await?;

        if role.is_system && role.name == "Owner" {
            let codes: HashSet<&str> = resolved.iter().map(|p| p.code.as_str()).collect();
            for protected in OWNER_PROTECTED_RBAC_PERMISSIONS {
                if !codes.contains(protected) {
                    return Err(AppError::Conflict(
                        "Izin inti RBAC tidak dapat dicabut dari role sistem Owner.".to_string(),
                    ));
                }
            }
        }

        RbacRepo::replace_role_permissions(&mut tx, role_id, &unique_perms).await?;
        let detail = RbacRepo::find_role_detail(&mut tx, role_id).await?;
        let affected_users = RbacRepo::list_user_ids_by_role(&mut tx, role_id).await?;
        tx.commit().await?;

        state
            .redis
            .invalidate_users_auth(tenant_id, &affected_users)
            .await?;
        Ok(detail)
    }

    pub async fn assign_role_permissions(
        state: &AppState,
        tenant_id: Uuid,
        role_id: Uuid,
        dto: AssignRolePermissionsDto,
    ) -> Result<RoleDetail, AppError> {
        let unique_perms = dedup_sorted_uuids(&dto.permission_ids);
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        RbacRepo::lock_role_for_update(&mut tx, role_id).await?;
        RbacRepo::resolve_permissions_by_ids(&mut tx, &unique_perms).await?;
        RbacRepo::add_role_permissions(&mut tx, role_id, &unique_perms).await?;
        let detail = RbacRepo::find_role_detail(&mut tx, role_id).await?;
        let affected_users = RbacRepo::list_user_ids_by_role(&mut tx, role_id).await?;
        tx.commit().await?;

        state
            .redis
            .invalidate_users_auth(tenant_id, &affected_users)
            .await?;
        Ok(detail)
    }

    pub async fn revoke_role_permission(
        state: &AppState,
        tenant_id: Uuid,
        role_id: Uuid,
        permission_id: Uuid,
    ) -> Result<RoleDetail, AppError> {
        let mut tx = TenantTx::begin(&state.db, tenant_id).await?;
        let role = RbacRepo::lock_role_for_update(&mut tx, role_id).await?;
        let perms = RbacRepo::resolve_permissions_by_ids(&mut tx, &[permission_id]).await?;

        if role.is_system
            && role.name == "Owner"
            && perms
                .first()
                .is_some_and(|p| OWNER_PROTECTED_RBAC_PERMISSIONS.contains(&p.code.as_str()))
        {
            return Err(AppError::Conflict(
                "Izin inti RBAC tidak dapat dicabut dari role sistem Owner.".to_string(),
            ));
        }

        let removed = RbacRepo::remove_role_permission(&mut tx, role_id, permission_id).await?;
        if !removed {
            return Err(AppError::NotFound(
                "Permission tidak terpasang pada role ini.".to_string(),
            ));
        }

        let detail = RbacRepo::find_role_detail(&mut tx, role_id).await?;
        let affected_users = RbacRepo::list_user_ids_by_role(&mut tx, role_id).await?;
        tx.commit().await?;

        state
            .redis
            .invalidate_users_auth(tenant_id, &affected_users)
            .await?;
        Ok(detail)
    }
}

pub fn dedup_sorted_uuids(ids: &[Uuid]) -> Vec<Uuid> {
    let mut set: Vec<Uuid> = ids.to_vec();
    set.sort_unstable();
    set.dedup();
    set
}
