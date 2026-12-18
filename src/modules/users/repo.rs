use crate::{
    db::TenantTx,
    error::AppError,
    modules::users::dto::{UserDetail, UserItem, UserRoleBrief, UserRow},
};
use sqlx::FromRow;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(FromRow)]
struct UserRoleJoinedRow {
    user_id: Uuid,
    id: Uuid,
    name: String,
    is_system: bool,
}

pub struct UsersRepo;

impl UsersRepo {
    pub async fn list_users(
        tx: &mut TenantTx<'_>,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<UserItem>, i64), AppError> {
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(tx.conn())
            .await?;

        let rows: Vec<UserRow> = sqlx::query_as(
            "SELECT id, email, name, is_active, created_at, updated_at \
             FROM users ORDER BY created_at DESC LIMIT $1 OFFSET $2",
        )
        .bind(limit)
        .bind(offset)
        .fetch_all(tx.conn())
        .await?;

        let user_ids: Vec<Uuid> = rows.iter().map(|u| u.id).collect();
        let mut roles_map = fetch_roles_by_user_ids(tx, &user_ids).await?;

        let items = rows
            .into_iter()
            .map(|u| UserItem {
                roles: roles_map.remove(&u.id).unwrap_or_default(),
                id: u.id,
                email: u.email,
                name: u.name,
                is_active: u.is_active,
                created_at: u.created_at,
                updated_at: u.updated_at,
            })
            .collect();

        Ok((items, total))
    }

    pub async fn find_user_detail(
        tx: &mut TenantTx<'_>,
        user_id: Uuid,
    ) -> Result<UserDetail, AppError> {
        let row: Option<UserRow> = sqlx::query_as(
            "SELECT id, email, name, is_active, created_at, updated_at \
             FROM users WHERE id = $1",
        )
        .bind(user_id)
        .fetch_optional(tx.conn())
        .await?;

        let user = row.ok_or_else(|| AppError::NotFound("User tidak ditemukan.".to_string()))?;
        let mut roles_map = fetch_roles_by_user_ids(tx, &[user.id]).await?;
        let permissions: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT p.code FROM permissions p \
             INNER JOIN role_permissions rp ON rp.permission_id = p.id \
             INNER JOIN user_roles ur ON ur.role_id = rp.role_id \
             WHERE ur.user_id = $1 ORDER BY p.code ASC",
        )
        .bind(user.id)
        .fetch_all(tx.conn())
        .await?;

        Ok(UserDetail {
            roles: roles_map.remove(&user.id).unwrap_or_default(),
            permissions,
            id: user.id,
            email: user.email,
            name: user.name,
            is_active: user.is_active,
            created_at: user.created_at,
            updated_at: user.updated_at,
        })
    }

    pub async fn lock_user_for_update(
        tx: &mut TenantTx<'_>,
        user_id: Uuid,
    ) -> Result<UserRow, AppError> {
        let row: Option<UserRow> = sqlx::query_as(
            "SELECT id, email, name, is_active, created_at, updated_at \
             FROM users WHERE id = $1 FOR UPDATE",
        )
        .bind(user_id)
        .fetch_optional(tx.conn())
        .await?;

        row.ok_or_else(|| AppError::NotFound("User tidak ditemukan.".to_string()))
    }

    pub async fn lock_roles_belong_to_tenant(
        tx: &mut TenantTx<'_>,
        unique_role_ids: &[Uuid],
    ) -> Result<(), AppError> {
        if unique_role_ids.is_empty() {
            return Ok(());
        }
        let found: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM roles WHERE id = ANY($1) ORDER BY id ASC FOR UPDATE",
        )
        .bind(unique_role_ids)
        .fetch_all(tx.conn())
        .await?;

        if found.len() != unique_role_ids.len() {
            return Err(AppError::NotFound(
                "Satu atau lebih role tidak ditemukan pada tenant ini.".to_string(),
            ));
        }
        Ok(())
    }

    pub async fn lock_owner_role_and_check_remaining(
        tx: &mut TenantTx<'_>,
        target_user_id: Uuid,
    ) -> Result<(Option<Uuid>, bool, i64), AppError> {
        let owner_role_id: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM roles WHERE name = 'Owner' AND is_system = true FOR UPDATE",
        )
        .fetch_optional(tx.conn())
        .await?;

        let Some(owner_rid) = owner_role_id else {
            return Ok((None, false, 0));
        };

        let target_is_owner: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM user_roles WHERE user_id = $1 AND role_id = $2)",
        )
        .bind(target_user_id)
        .bind(owner_rid)
        .fetch_one(tx.conn())
        .await?;

        let other_active_owners: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT u.id) FROM users u \
             INNER JOIN user_roles ur ON ur.user_id = u.id \
             WHERE ur.role_id = $1 AND u.is_active = true AND u.id <> $2",
        )
        .bind(owner_rid)
        .bind(target_user_id)
        .fetch_one(tx.conn())
        .await?;

        Ok((Some(owner_rid), target_is_owner, other_active_owners))
    }

    pub async fn create_user(
        tx: &mut TenantTx<'_>,
        user_id: Uuid,
        email: &str,
        password_hash: &str,
        name: &str,
        role_ids: &[Uuid],
    ) -> Result<(), AppError> {
        let tenant_id = tx.tenant_id();
        sqlx::query(
            "INSERT INTO users (id, tenant_id, email, password_hash, name, is_active) \
             VALUES ($1, $2, $3, $4, $5, true)",
        )
        .bind(user_id)
        .bind(tenant_id)
        .bind(email)
        .bind(password_hash)
        .bind(name)
        .execute(tx.conn())
        .await?;

        insert_user_roles(tx, user_id, role_ids).await
    }

    pub async fn update_user(
        tx: &mut TenantTx<'_>,
        user_id: Uuid,
        name: &str,
        is_active: bool,
    ) -> Result<(), AppError> {
        sqlx::query("UPDATE users SET name = $1, is_active = $2, updated_at = now() WHERE id = $3")
            .bind(name)
            .bind(is_active)
            .bind(user_id)
            .execute(tx.conn())
            .await?;
        Ok(())
    }

    pub async fn delete_user(tx: &mut TenantTx<'_>, user_id: Uuid) -> Result<(), AppError> {
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user_id)
            .execute(tx.conn())
            .await?;
        Ok(())
    }

    pub async fn replace_user_roles(
        tx: &mut TenantTx<'_>,
        user_id: Uuid,
        role_ids: &[Uuid],
    ) -> Result<(), AppError> {
        sqlx::query("DELETE FROM user_roles WHERE user_id = $1")
            .bind(user_id)
            .execute(tx.conn())
            .await?;
        insert_user_roles(tx, user_id, role_ids).await
    }

    pub async fn add_user_roles(
        tx: &mut TenantTx<'_>,
        user_id: Uuid,
        role_ids: &[Uuid],
    ) -> Result<(), AppError> {
        insert_user_roles(tx, user_id, role_ids).await
    }

    pub async fn count_user_roles(tx: &mut TenantTx<'_>, user_id: Uuid) -> Result<i64, AppError> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_roles WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(tx.conn())
            .await?;
        Ok(count)
    }

    pub async fn user_has_role(
        tx: &mut TenantTx<'_>,
        user_id: Uuid,
        role_id: Uuid,
    ) -> Result<bool, AppError> {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM user_roles WHERE user_id = $1 AND role_id = $2)",
        )
        .bind(user_id)
        .bind(role_id)
        .fetch_one(tx.conn())
        .await?;
        Ok(exists)
    }

    pub async fn remove_user_role(
        tx: &mut TenantTx<'_>,
        user_id: Uuid,
        role_id: Uuid,
    ) -> Result<bool, AppError> {
        let res = sqlx::query("DELETE FROM user_roles WHERE user_id = $1 AND role_id = $2")
            .bind(user_id)
            .bind(role_id)
            .execute(tx.conn())
            .await?;
        Ok(res.rows_affected() > 0)
    }
}

async fn insert_user_roles(
    tx: &mut TenantTx<'_>,
    user_id: Uuid,
    role_ids: &[Uuid],
) -> Result<(), AppError> {
    if role_ids.is_empty() {
        return Ok(());
    }
    let tenant_id = tx.tenant_id();
    sqlx::query(
        "INSERT INTO user_roles (user_id, role_id, tenant_id) \
         SELECT $1, rid, $2 FROM UNNEST($3::uuid[]) AS rid \
         ON CONFLICT (user_id, role_id) DO NOTHING",
    )
    .bind(user_id)
    .bind(tenant_id)
    .bind(role_ids)
    .execute(tx.conn())
    .await?;
    Ok(())
}

async fn fetch_roles_by_user_ids(
    tx: &mut TenantTx<'_>,
    user_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<UserRoleBrief>>, AppError> {
    let mut map: HashMap<Uuid, Vec<UserRoleBrief>> = HashMap::new();
    if user_ids.is_empty() {
        return Ok(map);
    }

    let rows: Vec<UserRoleJoinedRow> = sqlx::query_as(
        "SELECT ur.user_id, r.id, r.name, r.is_system \
         FROM user_roles ur \
         INNER JOIN roles r ON r.id = ur.role_id \
         WHERE ur.user_id = ANY($1) \
         ORDER BY r.is_system DESC, r.name ASC",
    )
    .bind(user_ids)
    .fetch_all(tx.conn())
    .await?;

    for row in rows {
        map.entry(row.user_id).or_default().push(UserRoleBrief {
            id: row.id,
            name: row.name,
            is_system: row.is_system,
        });
    }
    Ok(map)
}
