use async_trait::async_trait;
use chrono::{DateTime, Utc};
use sqlx::{postgres::PgPoolOptions, FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{
    domain::{
        AppError, ExperienceLevel, RotatedSession, Sex, TrainingGoal, TrainingProfile,
        UpsertedUser, User, UserStatus, VerifiedTelegramUser,
    },
    ports::AccountRepository,
};

#[derive(Clone)]
pub struct PostgresAccountRepository {
    pool: PgPool,
}

#[derive(FromRow)]
struct UserRow {
    id: Uuid,
    telegram_id: i64,
    username: Option<String>,
    display_name: String,
    avatar_url: Option<String>,
    status: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct TrainingProfileRow {
    user_id: Uuid,
    age: Option<i16>,
    sex: Option<String>,
    height_cm: Option<i16>,
    weight_kg: Option<rust_decimal::Decimal>,
    experience_level: Option<String>,
    goal: Option<String>,
    workouts_per_week: Option<i16>,
    updated_at: DateTime<Utc>,
}

impl TryFrom<UserRow> for User {
    type Error = AppError;
    fn try_from(row: UserRow) -> Result<Self, Self::Error> {
        let status = match row.status.as_str() {
            "active" => UserStatus::Active,
            "blocked" => UserStatus::Blocked,
            _ => return Err(AppError::Internal),
        };
        Ok(Self {
            id: row.id,
            telegram_id: row.telegram_id,
            username: row.username,
            display_name: row.display_name,
            avatar_url: row.avatar_url,
            status,
            created_at: row.created_at,
            updated_at: row.updated_at,
        })
    }
}

impl TryFrom<TrainingProfileRow> for TrainingProfile {
    type Error = AppError;
    fn try_from(row: TrainingProfileRow) -> Result<Self, Self::Error> {
        Ok(Self {
            user_id: row.user_id,
            age: row.age,
            sex: parse_sex(row.sex.as_deref())?,
            height_cm: row.height_cm,
            weight_kg: row.weight_kg,
            experience_level: parse_experience(row.experience_level.as_deref())?,
            goal: parse_goal(row.goal.as_deref())?,
            workouts_per_week: row.workouts_per_week,
            updated_at: row.updated_at,
        })
    }
}

impl PostgresAccountRepository {
    pub async fn connect(database_url: &str, max_connections: u32) -> Result<Self, AppError> {
        let pool = PgPoolOptions::new()
            .max_connections(max_connections)
            .connect(database_url)
            .await
            .map_err(|_| AppError::Unavailable)?;
        Ok(Self { pool })
    }

    pub fn from_pool(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn migrate(&self) -> Result<(), AppError> {
        sqlx::migrate!()
            .run(&self.pool)
            .await
            .map_err(|_| AppError::Internal)
    }

    async fn select_user_tx(
        tx: &mut Transaction<'_, Postgres>,
        telegram_id: i64,
    ) -> Result<User, AppError> {
        let row = sqlx::query_as::<_, UserRow>(
            "SELECT id, telegram_id, username, display_name, avatar_url, status, created_at, updated_at FROM users WHERE telegram_id = $1",
        )
        .bind(telegram_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(map_sqlx)?;
        row.try_into()
    }
}

#[async_trait]
impl AccountRepository for PostgresAccountRepository {
    async fn creator_profile(
        &self,
        user_id: Uuid,
    ) -> Result<Option<crate::domain::CreatorProfile>, AppError> {
        let row: Option<(Uuid, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT user_id, headline, bio, updated_at FROM creator_profiles WHERE user_id=$1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(row.map(
            |(user_id, headline, bio, updated_at)| crate::domain::CreatorProfile {
                user_id,
                headline,
                bio,
                updated_at,
            },
        ))
    }

    async fn save_creator_profile(
        &self,
        profile: &crate::domain::CreatorProfile,
    ) -> Result<crate::domain::CreatorProfile, AppError> {
        let (user_id,headline,bio,updated_at):(Uuid,String,String,DateTime<Utc>)=sqlx::query_as("INSERT INTO creator_profiles (user_id, headline, bio) VALUES ($1,$2,$3) ON CONFLICT (user_id) DO UPDATE SET headline=$2,bio=$3,updated_at=now() RETURNING user_id,headline,bio,updated_at")
            .bind(profile.user_id).bind(&profile.headline).bind(&profile.bio).fetch_one(&self.pool).await.map_err(map_sqlx)?;
        Ok(crate::domain::CreatorProfile {
            user_id,
            headline,
            bio,
            updated_at,
        })
    }
    async fn upsert_telegram_user(
        &self,
        input: &VerifiedTelegramUser,
    ) -> Result<UpsertedUser, AppError> {
        let mut tx = self.pool.begin().await.map_err(map_sqlx)?;
        let inserted = sqlx::query_scalar::<_, Uuid>(
            "INSERT INTO users (telegram_id, username, display_name, avatar_url) VALUES ($1, $2, $3, $4) ON CONFLICT (telegram_id) DO NOTHING RETURNING id",
        )
        .bind(input.telegram_id)
        .bind(&input.username)
        .bind(&input.display_name)
        .bind(&input.avatar_url)
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_sqlx)?;
        let is_new = inserted.is_some();
        if let Some(user_id) = inserted {
            sqlx::query(
                "INSERT INTO training_profiles (user_id) VALUES ($1) ON CONFLICT DO NOTHING",
            )
            .bind(user_id)
            .execute(&mut *tx)
            .await
            .map_err(map_sqlx)?;
        } else {
            sqlx::query("UPDATE users SET username = $2, avatar_url = $3, updated_at = now() WHERE telegram_id = $1")
                .bind(input.telegram_id)
                .bind(&input.username)
                .bind(&input.avatar_url)
                .execute(&mut *tx)
                .await
                .map_err(map_sqlx)?;
        }
        let user = Self::select_user_tx(&mut tx, input.telegram_id).await?;
        tx.commit().await.map_err(map_sqlx)?;
        Ok(UpsertedUser { user, is_new })
    }

    async fn find_user(&self, id: Uuid) -> Result<Option<User>, AppError> {
        let row = sqlx::query_as::<_, UserRow>(
            "SELECT id, telegram_id, username, display_name, avatar_url, status, created_at, updated_at FROM users WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?;
        row.map(TryInto::try_into).transpose()
    }

    async fn update_display_name(&self, id: Uuid, display_name: &str) -> Result<User, AppError> {
        let row = sqlx::query_as::<_, UserRow>(
            "UPDATE users SET display_name = $2, updated_at = now() WHERE id = $1 RETURNING id, telegram_id, username, display_name, avatar_url, status, created_at, updated_at",
        )
        .bind(id)
        .bind(display_name)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?
        .ok_or(AppError::NotFound)?;
        row.try_into()
    }

    async fn get_training_profile(&self, user_id: Uuid) -> Result<TrainingProfile, AppError> {
        let row = sqlx::query_as::<_, TrainingProfileRow>(
            "SELECT user_id, age, sex, height_cm, weight_kg, experience_level, goal, workouts_per_week, updated_at FROM training_profiles WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?
        .ok_or(AppError::NotFound)?;
        row.try_into()
    }

    async fn put_training_profile(
        &self,
        profile: &TrainingProfile,
    ) -> Result<TrainingProfile, AppError> {
        let row = sqlx::query_as::<_, TrainingProfileRow>(
            "UPDATE training_profiles SET age=$2, sex=$3, height_cm=$4, weight_kg=$5, experience_level=$6, goal=$7, workouts_per_week=$8, updated_at=now() WHERE user_id=$1 RETURNING user_id, age, sex, height_cm, weight_kg, experience_level, goal, workouts_per_week, updated_at",
        )
        .bind(profile.user_id)
        .bind(profile.age)
        .bind(profile.sex.as_ref().map(sex_str))
        .bind(profile.height_cm)
        .bind(profile.weight_kg)
        .bind(profile.experience_level.as_ref().map(experience_str))
        .bind(profile.goal.as_ref().map(goal_str))
        .bind(profile.workouts_per_week)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?
        .ok_or(AppError::NotFound)?;
        row.try_into()
    }

    async fn create_session(
        &self,
        user_id: Uuid,
        hash: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<(), AppError> {
        sqlx::query("INSERT INTO auth_sessions (user_id, refresh_token_hash, expires_at) VALUES ($1, $2, $3)")
            .bind(user_id)
            .bind(hash)
            .bind(expires_at)
            .execute(&self.pool)
            .await
            .map_err(map_sqlx)?;
        Ok(())
    }

    async fn rotate_session(
        &self,
        old_hash: &str,
        new_hash: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<Option<RotatedSession>, AppError> {
        let user_id = sqlx::query_scalar::<_, Uuid>(
            "UPDATE auth_sessions SET refresh_token_hash=$2, expires_at=$3 WHERE refresh_token_hash=$1 AND revoked_at IS NULL AND expires_at > now() AND EXISTS (SELECT 1 FROM users WHERE users.id=auth_sessions.user_id AND users.status='active') RETURNING user_id",
        )
        .bind(old_hash)
        .bind(new_hash)
        .bind(expires_at)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(user_id.map(|user_id| RotatedSession { user_id }))
    }

    async fn revoke_session(&self, user_id: Uuid, hash: &str) -> Result<bool, AppError> {
        let result = sqlx::query(
            "UPDATE auth_sessions SET revoked_at=now() WHERE user_id=$1 AND refresh_token_hash=$2 AND revoked_at IS NULL",
        )
        .bind(user_id)
        .bind(hash)
        .execute(&self.pool)
        .await
        .map_err(map_sqlx)?;
        Ok(result.rows_affected() == 1)
    }

    async fn ping(&self) -> Result<(), AppError> {
        sqlx::query_scalar::<_, i32>("SELECT 1")
            .fetch_one(&self.pool)
            .await
            .map_err(|_| AppError::Unavailable)?;
        Ok(())
    }
}

fn map_sqlx(error: sqlx::Error) -> AppError {
    tracing::error!(error = %error, "database operation failed");
    AppError::Internal
}

fn sex_str(value: &Sex) -> &'static str {
    match value {
        Sex::Male => "male",
        Sex::Female => "female",
        Sex::Other => "other",
    }
}
fn experience_str(value: &ExperienceLevel) -> &'static str {
    match value {
        ExperienceLevel::Beginner => "beginner",
        ExperienceLevel::Intermediate => "intermediate",
        ExperienceLevel::Advanced => "advanced",
    }
}
fn goal_str(value: &TrainingGoal) -> &'static str {
    match value {
        TrainingGoal::BuildMuscle => "build_muscle",
        TrainingGoal::GainStrength => "gain_strength",
        TrainingGoal::LoseWeight => "lose_weight",
        TrainingGoal::GeneralFitness => "general_fitness",
    }
}
fn parse_sex(value: Option<&str>) -> Result<Option<Sex>, AppError> {
    match value {
        None => Ok(None),
        Some("male") => Ok(Some(Sex::Male)),
        Some("female") => Ok(Some(Sex::Female)),
        Some("other") => Ok(Some(Sex::Other)),
        _ => Err(AppError::Internal),
    }
}
fn parse_experience(value: Option<&str>) -> Result<Option<ExperienceLevel>, AppError> {
    match value {
        None => Ok(None),
        Some("beginner") => Ok(Some(ExperienceLevel::Beginner)),
        Some("intermediate") => Ok(Some(ExperienceLevel::Intermediate)),
        Some("advanced") => Ok(Some(ExperienceLevel::Advanced)),
        _ => Err(AppError::Internal),
    }
}
fn parse_goal(value: Option<&str>) -> Result<Option<TrainingGoal>, AppError> {
    match value {
        None => Ok(None),
        Some("build_muscle") => Ok(Some(TrainingGoal::BuildMuscle)),
        Some("gain_strength") => Ok(Some(TrainingGoal::GainStrength)),
        Some("lose_weight") => Ok(Some(TrainingGoal::LoseWeight)),
        Some("general_fitness") => Ok(Some(TrainingGoal::GeneralFitness)),
        _ => Err(AppError::Internal),
    }
}
