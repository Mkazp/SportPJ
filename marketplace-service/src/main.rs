use marketplace_service::{
    config::Config,
    error::Error,
    http::{router, AppState},
    ports::{AccountsHttp, TelegramHttp},
    repository::Repository,
};
use std::{sync::Arc, time::Duration};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    if let Err(e) = run().await {
        tracing::error!(error=%e,"marketplace stopped");
        std::process::exit(1);
    }
}
async fn run() -> Result<(), Error> {
    let config = Arc::new(Config::from_env()?);
    tokio::fs::create_dir_all(&config.media_dir)
        .await
        .map_err(|_| Error::Internal)?;
    let probe = tokio::process::Command::new(&config.ffprobe)
        .arg("-version")
        .output()
        .await
        .map_err(|_| Error::Unavailable)?;
    if !probe.status.success() {
        return Err(Error::Unavailable);
    }
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&config.database_url)
        .await?;
    let repo = Repository { pool };
    repo.migrate().await?;
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(5))
        .build()
        .map_err(|_| Error::Internal)?;
    let state = AppState {
        repo,
        accounts: Arc::new(AccountsHttp {
            client: client.clone(),
            url: config.accounts_url.clone(),
            key: config.service_key.clone(),
        }),
        telegram: Arc::new(TelegramHttp {
            client,
            token: config.bot_token.clone(),
        }),
        config: config.clone(),
    };
    let app = router(state)?;
    let bind = format!("{}:{}", config.host, config.port);
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .map_err(|_| Error::Internal)?;
    tracing::info!(address=%bind,"marketplace listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await
        .map_err(|_| Error::Internal)
}
async fn shutdown() {
    let ctrl = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {()=ctrl=>{},()=term=>{}}
}
