use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::domain::{
    AppError, RotatedSession, TrainingProfile, UpsertedUser, User, VerifiedTelegramUser,
};

#[async_trait]
pub trait AccountRepository: Send + Sync {
    async fn creator_profile(
        &self,
        _user_id: Uuid,
    ) -> Result<Option<crate::domain::CreatorProfile>, AppError> {
        Ok(None)
    }
    async fn save_creator_profile(
        &self,
        _profile: &crate::domain::CreatorProfile,
    ) -> Result<crate::domain::CreatorProfile, AppError> {
        Err(AppError::Unavailable)
    }
    async fn upsert_telegram_user(
        &self,
        input: &VerifiedTelegramUser,
    ) -> Result<UpsertedUser, AppError>;
    async fn find_user(&self, id: Uuid) -> Result<Option<User>, AppError>;
    async fn update_display_name(&self, id: Uuid, display_name: &str) -> Result<User, AppError>;
    async fn get_training_profile(&self, user_id: Uuid) -> Result<TrainingProfile, AppError>;
    async fn put_training_profile(
        &self,
        profile: &TrainingProfile,
    ) -> Result<TrainingProfile, AppError>;
    async fn create_session(
        &self,
        user_id: Uuid,
        refresh_token_hash: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<(), AppError>;
    async fn rotate_session(
        &self,
        old_hash: &str,
        new_hash: &str,
        new_expires_at: DateTime<Utc>,
    ) -> Result<Option<RotatedSession>, AppError>;
    async fn revoke_session(
        &self,
        user_id: Uuid,
        refresh_token_hash: &str,
    ) -> Result<bool, AppError>;
    async fn ping(&self) -> Result<(), AppError>;
}

#[async_trait]
pub trait TelegramVerifier: Send + Sync {
    async fn verify(
        &self,
        init_data: &str,
        now: DateTime<Utc>,
    ) -> Result<VerifiedTelegramUser, AppError>;
}

pub trait AccessTokenProvider: Send + Sync {
    fn issue(&self, user_id: Uuid, now: DateTime<Utc>) -> Result<String, AppError>;
    fn verify(&self, token: &str, now: DateTime<Utc>) -> Result<Uuid, AppError>;
    fn expires_in_seconds(&self) -> i64;
}
