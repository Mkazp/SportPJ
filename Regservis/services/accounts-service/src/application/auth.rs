use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::{
    application::{hash_refresh_token, new_refresh_token},
    domain::{AppError, User, UserStatus},
    ports::{AccessTokenProvider, AccountRepository, TelegramVerifier},
};

#[derive(Clone)]
pub struct AuthService {
    repository: Arc<dyn AccountRepository>,
    verifier: Arc<dyn TelegramVerifier>,
    tokens: Arc<dyn AccessTokenProvider>,
    refresh_ttl: Duration,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthResult {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub is_new_user: bool,
    pub user: AuthUserView,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefreshResult {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthUserView {
    pub id: Uuid,
    pub telegram_id: i64,
    pub display_name: String,
    pub username: Option<String>,
    pub avatar_url: Option<String>,
}

impl From<User> for AuthUserView {
    fn from(value: User) -> Self {
        Self {
            id: value.id,
            telegram_id: value.telegram_id,
            display_name: value.display_name,
            username: value.username,
            avatar_url: value.avatar_url,
        }
    }
}

impl AuthService {
    pub fn new(
        repository: Arc<dyn AccountRepository>,
        verifier: Arc<dyn TelegramVerifier>,
        tokens: Arc<dyn AccessTokenProvider>,
        refresh_ttl_seconds: i64,
    ) -> Result<Self, AppError> {
        if refresh_ttl_seconds <= 0 {
            return Err(AppError::Internal);
        }
        Ok(Self {
            repository,
            verifier,
            tokens,
            refresh_ttl: Duration::seconds(refresh_ttl_seconds),
        })
    }

    pub async fn telegram_login(
        &self,
        init_data: &str,
        now: DateTime<Utc>,
    ) -> Result<AuthResult, AppError> {
        let verified = self.verifier.verify(init_data, now).await?;
        let upserted = self.repository.upsert_telegram_user(&verified).await?;
        if upserted.user.status != UserStatus::Active {
            return Err(AppError::Forbidden);
        }
        let access_token = self.tokens.issue(upserted.user.id, now)?;
        let refresh_token = new_refresh_token();
        self.repository
            .create_session(
                upserted.user.id,
                &hash_refresh_token(&refresh_token),
                now + self.refresh_ttl,
            )
            .await?;
        Ok(AuthResult {
            access_token,
            refresh_token,
            token_type: "Bearer",
            expires_in: self.tokens.expires_in_seconds(),
            is_new_user: upserted.is_new,
            user: upserted.user.into(),
        })
    }

    pub async fn refresh(
        &self,
        old_token: &str,
        now: DateTime<Utc>,
    ) -> Result<RefreshResult, AppError> {
        if old_token.len() != 64 {
            return Err(AppError::Unauthorized);
        }
        let new_token = new_refresh_token();
        let rotated = self
            .repository
            .rotate_session(
                &hash_refresh_token(old_token),
                &hash_refresh_token(&new_token),
                now + self.refresh_ttl,
            )
            .await?
            .ok_or(AppError::Unauthorized)?;
        let access_token = self.tokens.issue(rotated.user_id, now)?;
        Ok(RefreshResult {
            access_token,
            refresh_token: new_token,
            token_type: "Bearer",
            expires_in: self.tokens.expires_in_seconds(),
        })
    }

    pub async fn logout(&self, user_id: Uuid, refresh_token: &str) -> Result<(), AppError> {
        if refresh_token.len() != 64 {
            return Err(AppError::Unauthorized);
        }
        let revoked = self
            .repository
            .revoke_session(user_id, &hash_refresh_token(refresh_token))
            .await?;
        if !revoked {
            return Err(AppError::Unauthorized);
        }
        Ok(())
    }
}
