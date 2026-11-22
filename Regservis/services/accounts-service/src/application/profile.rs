use std::sync::Arc;

use chrono::Utc;
use serde::Serialize;
use uuid::Uuid;

use crate::{
    domain::{AppError, TrainingProfile, User},
    ports::AccountRepository,
};

#[derive(Clone)]
pub struct ProfileFacade {
    repository: Arc<dyn AccountRepository>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MyProfile {
    pub id: Uuid,
    pub telegram_id: i64,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub training_profile_completed: bool,
    pub created_at: chrono::DateTime<Utc>,
}

impl ProfileFacade {
    pub fn new(repository: Arc<dyn AccountRepository>) -> Self {
        Self { repository }
    }

    pub async fn get_me(&self, user_id: Uuid) -> Result<MyProfile, AppError> {
        let (user, training) = tokio::try_join!(
            self.repository.find_user(user_id),
            self.repository.get_training_profile(user_id)
        )?;
        let user = user.ok_or(AppError::NotFound)?;
        Ok(Self::view(user, training.is_complete()))
    }

    pub async fn update_display_name(
        &self,
        user_id: Uuid,
        display_name: &str,
    ) -> Result<MyProfile, AppError> {
        let trimmed = display_name.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 128 {
            return Err(AppError::field(
                "displayName",
                "must contain 1 to 128 characters",
            ));
        }
        let user = self
            .repository
            .update_display_name(user_id, trimmed)
            .await?;
        let training = self.repository.get_training_profile(user_id).await?;
        Ok(Self::view(user, training.is_complete()))
    }

    pub async fn get_training_profile(&self, user_id: Uuid) -> Result<TrainingProfile, AppError> {
        self.repository.get_training_profile(user_id).await
    }

    pub async fn put_training_profile(
        &self,
        mut input: TrainingProfile,
    ) -> Result<TrainingProfile, AppError> {
        input.validate()?;
        input.updated_at = Utc::now();
        self.repository.put_training_profile(&input).await
    }

    fn view(user: User, completed: bool) -> MyProfile {
        MyProfile {
            id: user.id,
            telegram_id: user.telegram_id,
            display_name: user.display_name,
            avatar_url: user.avatar_url,
            training_profile_completed: completed,
            created_at: user.created_at,
        }
    }
}
