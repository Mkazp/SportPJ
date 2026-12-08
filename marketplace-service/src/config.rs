use crate::error::Error;
use std::{env, path::PathBuf};
#[derive(Clone)]
pub struct Config {
    pub database_url: String,
    pub accounts_url: String,
    pub service_key: String,
    pub bot_token: String,
    pub webhook_secret: String,
    pub playback_secret: String,
    pub media_dir: PathBuf,
    pub public_url: String,
    pub host: String,
    pub port: u16,
    pub max_upload_bytes: u64,
    pub fee_bps: i32,
    pub origins: Vec<String>,
    pub ffprobe: String,
}
impl Config {
    pub fn from_env() -> Result<Self, Error> {
        let c = Self {
            database_url: required("DATABASE_URL")?,
            accounts_url: required("ACCOUNTS_URL")?,
            service_key: required("ACCOUNTS_SERVICE_KEY")?,
            bot_token: required("TELEGRAM_BOT_TOKEN")?,
            webhook_secret: required("TELEGRAM_WEBHOOK_SECRET")?,
            playback_secret: required("PLAYBACK_SECRET")?,
            media_dir: env::var("MEDIA_DIR").unwrap_or("media".into()).into(),
            public_url: env::var("PUBLIC_BASE_URL")
                .unwrap_or("http://localhost:8082".into())
                .trim_end_matches('/')
                .into(),
            host: env::var("SERVER_HOST").unwrap_or("127.0.0.1".into()),
            port: number("SERVER_PORT", 8082)?,
            max_upload_bytes: number("MAX_UPLOAD_BYTES", 1_073_741_824)?,
            fee_bps: number("PLATFORM_FEE_BPS", 0)?,
            origins: env::var("CORS_ALLOWED_ORIGINS")
                .unwrap_or("http://localhost:5173".into())
                .split(',')
                .map(|s| s.trim().into())
                .collect(),
            ffprobe: env::var("FFPROBE_BIN").unwrap_or("ffprobe".into()),
        };
        if c.service_key.len() < 32
            || c.playback_secret.len() < 32
            || c.webhook_secret.len() < 32
            || !(0..=10000).contains(&c.fee_bps)
            || c.max_upload_bytes == 0
            || c.max_upload_bytes > 10_737_418_240
        {
            return Err(Error::Validation(
                "secrets >=32 bytes, fee 0..10000, upload 1..10GiB".into(),
            ));
        }
        if !c
            .webhook_secret
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(Error::Validation(
                "invalid webhook secret characters".into(),
            ));
        }
        Ok(c)
    }
}
fn required(name: &str) -> Result<String, Error> {
    env::var(name)
        .ok()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| Error::Validation(format!("missing {name}")))
}
fn number<T: std::str::FromStr>(name: &str, default: T) -> Result<T, Error> {
    match env::var(name) {
        Ok(v) => v
            .parse()
            .map_err(|_| Error::Validation(format!("invalid {name}"))),
        Err(_) => Ok(default),
    }
}
