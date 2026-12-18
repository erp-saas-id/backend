use crate::{
    cache::CachedUserAuth,
    db::TenantTx,
    error::AppError,
    modules::rbac::dto::{PermissionItem, RoleDetail, RoleSummary},
};
use sqlx::{FromRow, PgPool};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(FromRow)]
struct RolePermissionRow {
    role_id: Uuid,
    id: Uuid,
    code: String,
    module: String,
    resource: String,
    action: String,
    description: String,
}

pub struct RbacRepo;

impl RbacRepo {
    pub async fn load_user_auth_for_cache(
        pool: &PgPool,
        tenant_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<CachedUserAuth>, AppError> {
        let mut tx = TenantTx::begin(pool, tenant_id).await?;
        let is_active: Option<bool> =
            sqlx::query_scalar("SELECT is_active FROM users WHERE id = $1")
                .bind(user_id)
                .fetch_optional(tx.conn())
                .await?;

        let Some(active) = is_active else {
            tx.commit().await?;
            return Ok(None);
        };

        if !active {
            tx.commit().await?;
            return Ok(Some(CachedUserAuth {
                is_active: false,
                roles: Vec::new(),
                permissions: HashSet::new(),
            }));
        }

        let roles: Vec<String> = sqlx::query_scalar(
            "SELECT r.name FROM roles r \
             INNER JOIN user_roles ur ON ur.role_id = r.id \
             WHERE ur.user_id = $1 ORDER BY r.name ASC",
        )
        .bind(user_id)
        .fetch_all(tx.conn())
        .await?;

        let perms: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT p.code FROM permissions p \
             INNER JOIN role_permissions rp ON rp.permission_id = p.id \
             INNER JOIN user_roles ur ON ur.role_id = rp.role_id \
             WHERE ur.user_id = $1 ORDER BY p.code ASC",
        )
        .bind(user_id)
        .fetch_all(tx.conn())
        .await?;

        tx.commit().await?;
        Ok(Some(CachedUserAuth {
            is_active: true,
            roles,
            permissions: perms.into_iter().collect(),
        }))
    }

    pub async fn list_permissions(pool: &PgPool) -> Result<Vec<PermissionItem>, AppError> {
        let rows: Vec<PermissionItem> = sqlx::query_as(
            "SELECT id, code, module, resource, action, description \
             FROM permissions ORDER BY module ASC, resource ASC, action ASC",
        )
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    pub async fn resolve_permissions_by_ids(
        tx: &mut TenantTx<'_>,
        unique_ids: &[Uuid],
    ) -> Result<Vec<PermissionItem>, AppError> {
        if unique_ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows: Vec<PermissionItem> = sqlx::query_as(
            "SELECT id, code, module, resource, action, description \
             FROM permissions WHERE id = ANY($1) ORDER BY code ASC",
        )
        .bind(unique_ids)
        .fetch_all(tx.conn())
        .await?;

        if rows.len() != unique_ids.len() {
            return Err(AppError::NotFound(
                "Satu atau lebih permission tidak ditemukan.".to_string(),
            ));
        }
        Ok(rows)
    }

    pub async fn list_roles(
        tx: &mut TenantTx<'_>,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<RoleDetail>, i64), AppError> {
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM roles")
            .fetch_one(tx.conn())
            .await?;

        let summaries: Vec<RoleSummary> = sqlx::query_as(
            "SELECT id, name, description, is_system, created_at, updated_at \
             FROM roles ORDER BY is_system DESC, name ASC LIMIT $1 OFFSET $2",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(tx.conn())
        .await?;

        let role_ids: Vec<Uuid> = summaries.iter().map(|r| r.id).collect();
        let mut perm_map = fetch_permissions_by_role_ids(tx, &role_ids).await?;

        let items = summaries
            .into_iter()
            .map(|r| RoleDetail {
                permissions: perm_map.remove(&r.id).unwrap_or_default(),
                id: r.id,
                name: r.name,
                description: r.description,
                is_system: r.is_system,
                created_at: r.created_at,
                updated_at: r.updated_at,
            })
            .collect();

        Ok((items, total))
    }

    pub async fn find_role_detail(
        tx: &mut TenantTx<'_>,
        role_id: Uuid,
    ) -> Result<RoleDetail, AppError> {
        let role: Option<RoleSummary> = sqlx::query_as(
            "SELECT id, name, description, is_system, created_at, updated_at \
             FROM roles WHERE id = $1",
        )
        .bind(role_id)
        .fetch_optional(tx.conn())
        .await?;

        let role = role.ok_or_else(|| AppError::NotFound("Role tidak ditemukan.".to_string()))?;
        let mut perm_map = fetch_permissions_by_role_ids(tx, &[role.id]).await?;

        Ok(RoleDetail {
            permissions: perm_map.remove(&role.id).unwrap_or_default(),
            id: role.id,
            name: role.name,
            description: role.description,
            is_system: role.is_system,
            created_at: role.created_at,
            updated_at: role.updated_at,
        })
    }

    pub async fn lock_role_for_update(
        tx: &mut TenantTx<'_>,
        role_id: Uuid,
    ) -> Result<RoleSummary, AppError> {
        let row: Option<RoleSummary> = sqlx::query_as(
            "SELECT id, name, description, is_system, created_at, updated_at \
             FROM roles WHERE id = $1 FOR UPDATE",
        )
        .bind(role_id)
        .fetch_optional(tx.conn())
        .await?;

        row.ok_or_else(|| AppError::NotFound("Role tidak ditemukan.".to_string()))
    }

    pub async fn create_role(
        tx: &mut TenantTx<'_>,
        role_id: Uuid,
        name: &str,
        description: &str,
        permission_ids: &[Uuid],
    ) -> Result<(), AppError> {
        let tenant_id = tx.tenant_id();
        sqlx::query(
            "INSERT INTO roles (id, tenant_id, name, description, is_system) \
             VALUES ($1, $2, $3, $4, false)",
        )
        .bind(role_id)
        .bind(tenant_id)
        .bind(name)
        .bind(description)
        .execute(tx.conn())
        .await?;

        insert_role_permissions(tx, role_id, permission_ids).await
    }

    pub async fn update_role(
        tx: &mut TenantTx<'_>,
        role_id: Uuid,
        name: &str,
        description: &str,
    ) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE roles SET name = $1, description = $2, updated_at = now() WHERE id = $3",
        )
        .bind(name)
        .bind(description)
        .bind(role_id)
        .execute(tx.conn())
        .await?;
        Ok(())
    }

    pub async fn delete_role(tx: &mut TenantTx<'_>, role_id: Uuid) -> Result<(), AppError> {
        sqlx::query("DELETE FROM roles WHERE id = $1")
            .bind(role_id)
            .execute(tx.conn())
            .await?;
        Ok(())
    }

    pub async fn replace_role_permissions(
        tx: &mut TenantTx<'_>,
        role_id: Uuid,
        permission_ids: &[Uuid],
    ) -> Result<(), AppError> {
        sqlx::query("DELETE FROM role_permissions WHERE role_id = $1")
            .bind(role_id)
            .execute(tx.conn())
            .await?;
        insert_role_permissions(tx, role_id, permission_ids).await
    }

    pub async fn add_role_permissions(
        tx: &mut TenantTx<'_>,
        role_id: Uuid,
        permission_ids: &[Uuid],
    ) -> Result<(), AppError> {
        insert_role_permissions(tx, role_id, permission_ids).await
    }

    pub async fn remove_role_permission(
        tx: &mut TenantTx<'_>,
        role_id: Uuid,
        permission_id: Uuid,
    ) -> Result<bool, AppError> {
        let res =
            sqlx::query("DELETE FROM role_permissions WHERE role_id = $1 AND permission_id = $2")
                .bind(role_id)
                .bind(permission_id)
                .execute(tx.conn())
                .await?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn list_user_ids_by_role(
        tx: &mut TenantTx<'_>,
        role_id: Uuid,
    ) -> Result<Vec<Uuid>, AppError> {
        let ids: Vec<Uuid> =
            sqlx::query_scalar("SELECT user_id FROM user_roles WHERE role_id = $1")
                .bind(role_id)
                .fetch_all(tx.conn())
                .await?;
        Ok(ids)
    }
}

async fn insert_role_permissions(
    tx: &mut TenantTx<'_>,
    role_id: Uuid,
    permission_ids: &[Uuid],
) -> Result<(), AppError> {
    if permission_ids.is_empty() {
        return Ok(());
    }
    let tenant_id = tx.tenant_id();
    sqlx::query(
        "INSERT INTO role_permissions (role_id, permission_id, tenant_id) \
         SELECT $1, pid, $2 FROM UNNEST($3::uuid[]) AS pid \
         ON CONFLICT (role_id, permission_id) DO NOTHING",
    )
    .bind(role_id)
    .bind(tenant_id)
    .bind(permission_ids)
    .execute(tx.conn())
    .await?;
    Ok(())
}

async fn fetch_permissions_by_role_ids(
    tx: &mut TenantTx<'_>,
    role_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<PermissionItem>>, AppError> {
    let mut map: HashMap<Uuid, Vec<PermissionItem>> = HashMap::new();
    if role_ids.is_empty() {
        return Ok(map);
    }

    let rows: Vec<RolePermissionRow> = sqlx::query_as(
        "SELECT rp.role_id, p.id, p.code, p.module, p.resource, p.action, p.description \
         FROM role_permissions rp \
         INNER JOIN permissions p ON p.id = rp.permission_id \
         WHERE rp.role_id = ANY($1) \
         ORDER BY p.code ASC",
    )
    .bind(role_ids)
    .fetch_all(tx.conn())
    .await?;

    for row in rows {
        map.entry(row.role_id).or_default().push(PermissionItem {
            id: row.id,
            code: row.code,
            module: row.module,
            resource: row.resource,
            action: row.action,
            description: row.description,
        });
    }
    Ok(map)
}
