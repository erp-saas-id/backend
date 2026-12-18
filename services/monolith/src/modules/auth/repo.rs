use crate::{
    db::TenantTx,
    error::AppError,
    modules::{
        auth::dto::{LoginUserRecord, RegisterTenantResult, UserProfileRow},
        rbac::catalog::{ALL_PERMISSION_CODES, MANAGER_PERMISSION_CODES, STAFF_PERMISSION_CODES},
    },
};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

pub struct AuthRepo;

impl AuthRepo {
    pub async fn register_tenant_atomic(
        pool: &PgPool,
        tenant_name: &str,
        tenant_slug: &str,
        admin_name: &str,
        admin_email: &str,
        password_hash: &str,
    ) -> Result<RegisterTenantResult, AppError> {
        let mut tx = pool.begin().await?;
        let tenant_id = Uuid::now_v7();
        let owner_user_id = Uuid::now_v7();

        sqlx::query("INSERT INTO tenants (id, name, slug, is_active) VALUES ($1, $2, $3, true)")
            .bind(tenant_id)
            .bind(tenant_name)
            .bind(tenant_slug)
            .execute(&mut *tx)
            .await
            .map_err(map_register_conflict)?;

        sqlx::query("SELECT set_config('app.current_tenant_id', $1, true)")
            .bind(tenant_id.to_string())
            .execute(&mut *tx)
            .await?;

        let owner_role_id = seed_system_roles(&mut tx, tenant_id).await?;
        insert_owner_user(
            &mut tx,
            tenant_id,
            owner_user_id,
            owner_role_id,
            admin_email,
            password_hash,
            admin_name,
        )
        .await?;
        seed_default_accounts(&mut tx, tenant_id).await?;

        tx.commit().await?;
        Ok(RegisterTenantResult {
            tenant_id,
            slug: tenant_slug.to_string(),
            name: tenant_name.to_string(),
            owner_user_id,
        })
    }

    pub async fn find_user_for_login(
        tx: &mut TenantTx<'_>,
        email: &str,
    ) -> Result<Option<LoginUserRecord>, AppError> {
        let row: Option<LoginUserRecord> = sqlx::query_as(
            "SELECT id, email, name, password_hash, is_active FROM users WHERE email = $1",
        )
        .bind(email)
        .fetch_optional(tx.conn())
        .await?;
        Ok(row)
    }

    pub async fn find_user_profile(
        tx: &mut TenantTx<'_>,
        user_id: Uuid,
    ) -> Result<UserProfileRow, AppError> {
        let row: Option<UserProfileRow> =
            sqlx::query_as("SELECT id, email, name, is_active FROM users WHERE id = $1")
                .bind(user_id)
                .fetch_optional(tx.conn())
                .await?;
        row.ok_or_else(|| AppError::NotFound("Profil pengguna tidak ditemukan.".to_string()))
    }
}

fn map_register_conflict(err: sqlx::Error) -> AppError {
    if let sqlx::Error::Database(db_err) = &err
        && db_err.code().as_deref() == Some("23505")
    {
        return AppError::Conflict("Subdomain/Slug tenant sudah digunakan.".to_string());
    }
    AppError::from(err)
}

async fn seed_system_roles(conn: &mut PgConnection, tenant_id: Uuid) -> Result<Uuid, AppError> {
    let owner_role_id = create_role_with_codes(
        conn,
        tenant_id,
        "Owner",
        "Pemilik tenant dengan akses penuh",
        &ALL_PERMISSION_CODES,
    )
    .await?;
    create_role_with_codes(
        conn,
        tenant_id,
        "Manager",
        "Manajer operasional inventaris dan akuntansi",
        &MANAGER_PERMISSION_CODES,
    )
    .await?;
    create_role_with_codes(
        conn,
        tenant_id,
        "Staff",
        "Staf operasional harian inventaris dan penjualan",
        &STAFF_PERMISSION_CODES,
    )
    .await?;
    Ok(owner_role_id)
}

async fn create_role_with_codes(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    name: &str,
    description: &str,
    codes: &[&str],
) -> Result<Uuid, AppError> {
    let role_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO roles (id, tenant_id, name, description, is_system) \
         VALUES ($1, $2, $3, $4, true)",
    )
    .bind(role_id)
    .bind(tenant_id)
    .bind(name)
    .bind(description)
    .execute(&mut *conn)
    .await?;

    let code_vec: Vec<&str> = codes.to_vec();
    sqlx::query(
        "INSERT INTO role_permissions (role_id, permission_id, tenant_id) \
         SELECT $1, id, $2 FROM permissions WHERE code = ANY($3)",
    )
    .bind(role_id)
    .bind(tenant_id)
    .bind(code_vec)
    .execute(&mut *conn)
    .await?;

    Ok(role_id)
}

async fn insert_owner_user(
    conn: &mut PgConnection,
    tenant_id: Uuid,
    user_id: Uuid,
    owner_role_id: Uuid,
    email: &str,
    password_hash: &str,
    name: &str,
) -> Result<(), AppError> {
    sqlx::query(
        "INSERT INTO users (id, tenant_id, email, password_hash, name, is_active) \
         VALUES ($1, $2, $3, $4, $5, true)",
    )
    .bind(user_id)
    .bind(tenant_id)
    .bind(email)
    .bind(password_hash)
    .bind(name)
    .execute(&mut *conn)
    .await?;

    sqlx::query("INSERT INTO user_roles (user_id, role_id, tenant_id) VALUES ($1, $2, $3)")
        .bind(user_id)
        .bind(owner_role_id)
        .bind(tenant_id)
        .execute(&mut *conn)
        .await?;

    Ok(())
}

async fn seed_default_accounts(conn: &mut PgConnection, tenant_id: Uuid) -> Result<(), AppError> {
    let defaults = [
        ("1001", "Kas", "asset"),
        ("1002", "Piutang Usaha", "asset"),
        ("1003", "Persediaan", "asset"),
        ("4001", "Pendapatan", "revenue"),
    ];

    for (code, name, account_type) in defaults {
        sqlx::query(
            "INSERT INTO accounts (id, tenant_id, code, name, account_type, is_system, is_active) \
             VALUES ($1, $2, $3, $4, $5, true, true)",
        )
        .bind(Uuid::now_v7())
        .bind(tenant_id)
        .bind(code)
        .bind(name)
        .bind(account_type)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
