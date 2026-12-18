use anyhow::{Context, Result, bail};
use sqlx::postgres::PgPoolOptions;
use std::env;

fn validate_pg_identifier(ident: &str) -> Result<&str> {
    let valid_start = ident
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_');
    let valid_body = ident
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if ident.is_empty() || ident.len() > 63 || !valid_start || !valid_body {
        bail!("APP_DB_USER must be a lowercase PostgreSQL identifier (1-63 chars)");
    }
    Ok(ident)
}

fn quote_sql_literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

async fn ensure_app_role(pool: &sqlx::PgPool, db_user: &str, db_password: &str) -> Result<()> {
    let existing: Option<(bool, bool)> =
        sqlx::query_as("SELECT rolsuper, rolbypassrls FROM pg_roles WHERE rolname = $1")
            .bind(db_user)
            .fetch_optional(pool)
            .await
            .context("failed checking pg_roles")?;

    match existing {
        Some((true, _)) | Some((_, true)) => {
            bail!("role '{db_user}' must not have SUPERUSER or BYPASSRLS privileges");
        }
        Some((false, false)) => {}
        None => {
            let quoted_pass = quote_sql_literal(db_password);
            let role_sql = format!(
                "CREATE ROLE {db_user} WITH LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS PASSWORD {quoted_pass}"
            );
            sqlx::raw_sql(&role_sql)
                .execute(pool)
                .await
                .context("failed creating runtime app role")?;
        }
    }

    let grants = [
        format!("GRANT USAGE ON SCHEMA public TO {db_user}"),
        format!("GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO {db_user}"),
        format!("GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO {db_user}"),
        format!(
            "ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO {db_user}"
        ),
        format!(
            "ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT USAGE, SELECT ON SEQUENCES TO {db_user}"
        ),
    ];
    for stmt in grants {
        sqlx::raw_sql(&stmt)
            .execute(pool)
            .await
            .context("failed applying schema and table privileges to runtime app role")?;
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let _ = dotenvy::dotenv();
    let migration_url =
        env::var("MIGRATION_DATABASE_URL").context("MIGRATION_DATABASE_URL must be set")?;
    let raw_user = env::var("APP_DB_USER").unwrap_or_else(|_| "erp_app_user".to_string());
    let db_user = validate_pg_identifier(&raw_user)?;
    let db_password = env::var("APP_DB_PASSWORD").context("APP_DB_PASSWORD must be set")?;
    if db_password.trim().is_empty() {
        bail!("APP_DB_PASSWORD must not be empty");
    }

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&migration_url)
        .await
        .context("failed connecting to PostgreSQL via MIGRATION_DATABASE_URL")?;

    ensure_app_role(&pool, db_user, &db_password).await?;
    println!("Runtime database role '{db_user}' verified and granted privileges.");
    Ok(())
}
