use erp_backend::{AppConfig, AppState, build_router, cache::RedisCache, db::create_pg_pool};
use std::net::SocketAddr;
use tokio::net::TcpListener;
use tracing_subscriber::{EnvFilter, fmt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    fmt().with_env_filter(filter).json().init();

    let config = AppConfig::from_env()?;
    let db = create_pg_pool(&config.database_url).await?;
    let redis = RedisCache::new(&config.redis_url).await?;

    let addr: SocketAddr = format!("{}:{}", config.app_host, config.app_port).parse()?;
    let state = AppState::new(config, db, redis);
    let router = build_router(state.clone());

    let listener = TcpListener::bind(addr).await?;
    tracing::info!(%addr, "erp-backend listening");

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    state.db.close().await;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sigterm) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sigterm.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received, closing server");
}
