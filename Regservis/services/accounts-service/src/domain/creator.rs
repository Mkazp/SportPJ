use super::AppError;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatorProfile {
    pub user_id: Uuid,
    pub headline: String,
    pub bio: String,
    pub updated_at: DateTime<Utc>,
}

impl CreatorProfile {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.headline.chars().count() > 120 {
            return Err(AppError::field("headline", "maximum 120 characters"));
        }
        if self.bio.chars().count() > 2000 {
            return Err(AppError::field("bio", "maximum 2000 characters"));
        }
        Ok(())
    }
}
