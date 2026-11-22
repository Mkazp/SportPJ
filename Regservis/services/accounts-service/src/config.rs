use std::{env, net::IpAddr, str::FromStr};

use crate::domain::AppError;

#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub telegram_bot_token: String,
    pub jwt_secret: String,
    pub jwt_issuer: String,
    pub jwt_audience: String,
    pub access_token_ttl_seconds: i64,
    pub refresh_token_ttl_seconds: i64,
    pub telegram_auth_ttl_seconds: i64,
    pub telegram_future_skew_seconds: i64,
    pub server_host: IpAddr,
    pub server_port: u16,
    pub cors_allowed_origins: Vec<String>,
    pub database_max_connections: u32,
}

impl Config {
    pub fn from_env() -> Result<Self, AppError> {
        let jwt_secret = required("JWT_SECRET")?;
        if jwt_secret.len() < 32 {
            return Err(AppError::Internal);
        }
        Ok(Self {
            database_url: required("DATABASE_URL")?,
            telegram_bot_token: required("TELEGRAM_BOT_TOKEN")?,
            jwt_secret,
            jwt_issuer: optional("JWT_ISSUER", "smart-strength-accounts"),
            jwt_audience: optional("JWT_AUDIENCE", "smart-strength-api"),
            access_token_ttl_seconds: parse("ACCESS_TOKEN_TTL_SECONDS", "900")?,
            refresh_token_ttl_seconds: parse("REFRESH_TOKEN_TTL_SECONDS", "2592000")?,
            telegram_auth_ttl_seconds: parse("TELEGRAM_AUTH_TTL_SECONDS", "600")?,
            telegram_future_skew_seconds: parse("TELEGRAM_FUTURE_SKEW_SECONDS", "30")?,
            server_host: IpAddr::from_str(&optional("SERVER_HOST", "0.0.0.0"))
                .map_err(|_| AppError::Internal)?,
            server_port: parse("SERVER_PORT", "8081")?,
            cors_allowed_origins: optional("CORS_ALLOWED_ORIGINS", "http://localhost:5173")
                .split(',')
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToOwned::to_owned)
                .collect(),
            database_max_connections: parse("DATABASE_MAX_CONNECTIONS", "10")?,
        })
    }
}

fn required(name: &str) -> Result<String, AppError> {
    env::var(name).map_err(|_| {
        tracing::error!(variable = name, "required environment variable is missing");
        AppError::Internal
    })
}

fn optional(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.to_owned())
}

fn parse<T: FromStr>(name: &str, default: &str) -> Result<T, AppError> {
    optional(name, default).parse().map_err(|_| {
        tracing::error!(variable = name, "environment variable has an invalid value");
        AppError::Internal
    })
}
