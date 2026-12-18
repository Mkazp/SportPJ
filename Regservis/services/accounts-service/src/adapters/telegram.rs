use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::{DateTime, Duration, TimeZone, Utc};
use hmac::{Hmac, Mac};
use serde::Deserialize;
use sha2::Sha256;

use crate::{
    domain::{AppError, VerifiedTelegramUser},
    ports::TelegramVerifier,
};

type HmacSha256 = Hmac<Sha256>;

pub struct TelegramAuthAdapter {
    bot_token: String,
    ttl: Duration,
    future_skew: Duration,
}

#[derive(Debug, Deserialize)]
struct TelegramUserPayload {
    id: i64,
    first_name: Option<String>,
    last_name: Option<String>,
    username: Option<String>,
    photo_url: Option<String>,
}

impl TelegramAuthAdapter {
    pub fn new(
        bot_token: String,
        ttl_seconds: i64,
        future_skew_seconds: i64,
    ) -> Result<Self, AppError> {
        if bot_token.is_empty() || ttl_seconds <= 0 || future_skew_seconds < 0 {
            return Err(AppError::Internal);
        }
        Ok(Self {
            bot_token,
            ttl: Duration::seconds(ttl_seconds),
            future_skew: Duration::seconds(future_skew_seconds),
        })
    }

    fn verify_sync(
        &self,
        init_data: &str,
        now: DateTime<Utc>,
    ) -> Result<VerifiedTelegramUser, AppError> {
        if init_data.is_empty() || init_data.len() > 16_384 {
            return Err(AppError::Unauthorized);
        }
        let mut fields = BTreeMap::new();
        for (key, value) in url::form_urlencoded::parse(init_data.as_bytes()) {
            if fields
                .insert(key.into_owned(), value.into_owned())
                .is_some()
            {
                return Err(AppError::Unauthorized);
            }
        }
        let received_hash = fields.remove("hash").ok_or(AppError::Unauthorized)?;
        let received_hash = hex::decode(received_hash).map_err(|_| AppError::Unauthorized)?;
        if received_hash.len() != 32 {
            return Err(AppError::Unauthorized);
        }
        let data_check_string = fields
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect::<Vec<_>>()
            .join("\n");

        let mut secret_mac =
            HmacSha256::new_from_slice(b"WebAppData").map_err(|_| AppError::Internal)?;
        secret_mac.update(self.bot_token.as_bytes());
        let secret_key = secret_mac.finalize().into_bytes();
        let mut signature_mac =
            HmacSha256::new_from_slice(&secret_key).map_err(|_| AppError::Internal)?;
        signature_mac.update(data_check_string.as_bytes());
        signature_mac
            .verify_slice(&received_hash)
            .map_err(|_| AppError::Unauthorized)?;

        let auth_timestamp = fields
            .get("auth_date")
            .ok_or(AppError::Unauthorized)?
            .parse::<i64>()
            .map_err(|_| AppError::Unauthorized)?;
        let auth_date = Utc
            .timestamp_opt(auth_timestamp, 0)
            .single()
            .ok_or(AppError::Unauthorized)?;
        if auth_date < now - self.ttl || auth_date > now + self.future_skew {
            return Err(AppError::Unauthorized);
        }
        let user_json = fields.get("user").ok_or(AppError::Unauthorized)?;
        let external: TelegramUserPayload =
            serde_json::from_str(user_json).map_err(|_| AppError::Unauthorized)?;
        if external.id <= 0 {
            return Err(AppError::Unauthorized);
        }
        let display_name = [
            external.first_name.as_deref(),
            external.last_name.as_deref(),
        ]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
        let display_name = if display_name.is_empty() {
            "Спортсмен".to_owned()
        } else {
            display_name.chars().take(128).collect()
        };
        Ok(VerifiedTelegramUser {
            telegram_id: external.id,
            username: external
                .username
                .filter(|value| value.chars().count() <= 64),
            display_name,
            avatar_url: external.photo_url,
        })
    }
}

#[async_trait]
impl TelegramVerifier for TelegramAuthAdapter {
    async fn verify(
        &self,
        init_data: &str,
        now: DateTime<Utc>,
    ) -> Result<VerifiedTelegramUser, AppError> {
        self.verify_sync(init_data, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signed_init_data(bot_token: &str, auth_date: i64, user_json: &str) -> String {
        let encoded_user: String =
            url::form_urlencoded::byte_serialize(user_json.as_bytes()).collect();
        let check = format!("auth_date={auth_date}\nquery_id=test-query\nuser={user_json}");
        let mut secret_mac =
            HmacSha256::new_from_slice(b"WebAppData").unwrap_or_else(|error| panic!("{error}"));
        secret_mac.update(bot_token.as_bytes());
        let secret = secret_mac.finalize().into_bytes();
        let mut mac = HmacSha256::new_from_slice(&secret).unwrap_or_else(|error| panic!("{error}"));
        mac.update(check.as_bytes());
        let hash = hex::encode(mac.finalize().into_bytes());
        format!("query_id=test-query&user={encoded_user}&auth_date={auth_date}&hash={hash}")
    }

    #[tokio::test]
    async fn accepts_valid_signature_and_uses_fallback_name() {
        let now = Utc
            .timestamp_opt(1_800_000_000, 0)
            .single()
            .unwrap_or_else(|| panic!("invalid test timestamp"));
        let adapter = TelegramAuthAdapter::new("123:test-token".into(), 600, 30)
            .unwrap_or_else(|error| panic!("{error}"));
        let data = signed_init_data(
            "123:test-token",
            now.timestamp(),
            r#"{"id":1,"first_name":""}"#,
        );
        let user = adapter
            .verify(&data, now)
            .await
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(user.telegram_id, 1);
        assert_eq!(user.display_name, "Спортсмен");
    }

    #[tokio::test]
    async fn rejects_changed_field_bad_json_duplicate_and_time_bounds() {
        let now = Utc
            .timestamp_opt(1_800_000_000, 0)
            .single()
            .unwrap_or_else(|| panic!("invalid test timestamp"));
        let adapter = TelegramAuthAdapter::new("123:test-token".into(), 600, 30)
            .unwrap_or_else(|error| panic!("{error}"));
        let valid = signed_init_data(
            "123:test-token",
            now.timestamp(),
            r#"{"id":1,"first_name":"Ada"}"#,
        );
        assert!(adapter
            .verify(&valid.replace("Ada", "Eve"), now)
            .await
            .is_err());

        let malformed = signed_init_data("123:test-token", now.timestamp(), "not-json");
        assert!(adapter.verify(&malformed, now).await.is_err());
        assert!(adapter
            .verify(&(valid.clone() + "&auth_date=1"), now)
            .await
            .is_err());

        let expired = signed_init_data(
            "123:test-token",
            (now - Duration::seconds(601)).timestamp(),
            r#"{"id":1}"#,
        );
        assert!(adapter.verify(&expired, now).await.is_err());
        let future = signed_init_data(
            "123:test-token",
            (now + Duration::seconds(31)).timestamp(),
            r#"{"id":1}"#,
        );
        assert!(adapter.verify(&future, now).await.is_err());
    }
}
