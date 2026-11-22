use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UserStatus {
    Active,
    Blocked,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: Uuid,
    pub telegram_id: i64,
    pub username: Option<String>,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub status: UserStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VerifiedTelegramUser {
    pub telegram_id: i64,
    pub username: Option<String>,
    pub display_name: String,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct UpsertedUser {
    pub user: User,
    pub is_new: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Sex {
    Male,
    Female,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExperienceLevel {
    Beginner,
    Intermediate,
    Advanced,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrainingGoal {
    BuildMuscle,
    GainStrength,
    LoseWeight,
    GeneralFitness,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TrainingProfile {
    pub user_id: Uuid,
    pub age: Option<i16>,
    pub sex: Option<Sex>,
    pub height_cm: Option<i16>,
    #[serde(with = "rust_decimal::serde::float_option")]
    pub weight_kg: Option<Decimal>,
    pub experience_level: Option<ExperienceLevel>,
    pub goal: Option<TrainingGoal>,
    pub workouts_per_week: Option<i16>,
    pub updated_at: DateTime<Utc>,
}

impl TrainingProfile {
    pub fn validate(&self) -> Result<(), crate::domain::AppError> {
        if let Some(value) = self.age {
            if !(14..=100).contains(&value) {
                return Err(crate::domain::AppError::field(
                    "age",
                    "must be between 14 and 100",
                ));
            }
        }
        if let Some(value) = self.height_cm {
            if !(100..=250).contains(&value) {
                return Err(crate::domain::AppError::field(
                    "heightCm",
                    "must be between 100 and 250",
                ));
            }
        }
        if let Some(value) = self.weight_kg {
            if value < Decimal::new(20, 0) || value > Decimal::new(400, 0) {
                return Err(crate::domain::AppError::field(
                    "weightKg",
                    "must be between 20 and 400",
                ));
            }
        }
        if let Some(value) = self.workouts_per_week {
            if !(1..=7).contains(&value) {
                return Err(crate::domain::AppError::field(
                    "workoutsPerWeek",
                    "must be between 1 and 7",
                ));
            }
        }
        Ok(())
    }

    pub fn is_complete(&self) -> bool {
        self.age.is_some()
            && self.sex.is_some()
            && self.height_cm.is_some()
            && self.weight_kg.is_some()
            && self.experience_level.is_some()
            && self.goal.is_some()
            && self.workouts_per_week.is_some()
    }
}

#[derive(Debug, Clone)]
pub struct RotatedSession {
    pub user_id: Uuid,
}
