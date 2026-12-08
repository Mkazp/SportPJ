use std::{net::SocketAddr, sync::Arc};

use accounts_service::{
    adapters::{
        http::{router_with_service_key, AppState},
        postgres::PostgresAccountRepository,
        telegram::TelegramAuthAdapter,
    },
    application::{AuthService, JwtTokenProvider, ProfileFacade},
    config::Config,
    domain::AppError,
    ports::{AccessTokenProvider, AccountRepository, TelegramVerifier},
};
use tokio::signal;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,tower_http=info")),
        )
        .init();
    if let Err(error) = run().await {
        tracing::error!(%error, "accounts service stopped");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), AppError> {
    let config = Config::from_env()?;
    let repository_impl = Arc::new(
        PostgresAccountRepository::connect(&config.database_url, config.database_max_connections)
            .await?,
    );
    repository_impl.migrate().await?;
    let repository: Arc<dyn AccountRepository> = repository_impl;
    let verifier: Arc<dyn TelegramVerifier> = Arc::new(TelegramAuthAdapter::new(
        config.telegram_bot_token,
        config.telegram_auth_ttl_seconds,
        config.telegram_future_skew_seconds,
    )?);
    let tokens: Arc<dyn AccessTokenProvider> = Arc::new(JwtTokenProvider::new(
        &config.jwt_secret,
        config.jwt_issuer,
        config.jwt_audience,
        config.access_token_ttl_seconds,
    )?);
    let auth = Arc::new(AuthService::new(
        repository.clone(),
        verifier,
        tokens.clone(),
        config.refresh_token_ttl_seconds,
    )?);
    let profile = Arc::new(ProfileFacade::new(repository.clone()));
    let app = router_with_service_key(
        AppState {
            auth,
            profile,
            repository,
            tokens,
        },
        &config.cors_allowed_origins,
        std::env::var("ACCOUNTS_SERVICE_KEY")
            .ok()
            .filter(|v| v.len() >= 32),
    )?;
    let address = SocketAddr::from((config.server_host, config.server_port));
    let listener = tokio::net::TcpListener::bind(address)
        .await
        .map_err(|_| AppError::Internal)?;
    tracing::info!(%address, "accounts service listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|_| AppError::Internal)
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! { () = ctrl_c => {}, () = terminate => {} }
}
