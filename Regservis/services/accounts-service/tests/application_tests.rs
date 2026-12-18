use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use accounts_service::{
    application::{AuthService, JwtTokenProvider, ProfileFacade},
    domain::{
        AppError, RotatedSession, TrainingProfile, UpsertedUser, User, UserStatus,
        VerifiedTelegramUser,
    },
    ports::{AccessTokenProvider, AccountRepository, TelegramVerifier},
};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

struct StubVerifier;

#[async_trait]
impl TelegramVerifier for StubVerifier {
    async fn verify(&self, _: &str, _: DateTime<Utc>) -> Result<VerifiedTelegramUser, AppError> {
        Ok(VerifiedTelegramUser {
            telegram_id: 1,
            username: None,
            display_name: "Спортсмен".into(),
            avatar_url: None,
        })
    }
}

struct MemoryRepository {
    user: Mutex<Option<User>>,
    training: Mutex<HashMap<Uuid, TrainingProfile>>,
    sessions: Mutex<HashMap<String, Uuid>>,
}

impl MemoryRepository {
    fn new() -> Self {
        Self {
            user: Mutex::new(None),
            training: Mutex::new(HashMap::new()),
            sessions: Mutex::new(HashMap::new()),
        }
    }
}

#[async_trait]
impl AccountRepository for MemoryRepository {
    async fn upsert_telegram_user(
        &self,
        input: &VerifiedTelegramUser,
    ) -> Result<UpsertedUser, AppError> {
        let mut guard = self.user.lock().map_err(|_| AppError::Internal)?;
        let is_new = guard.is_none();
        let now = Utc::now();
        let user = guard.clone().unwrap_or_else(|| User {
            id: Uuid::from_u128(1),
            telegram_id: input.telegram_id,
            username: input.username.clone(),
            display_name: input.display_name.clone(),
            avatar_url: input.avatar_url.clone(),
            status: UserStatus::Active,
            created_at: now,
            updated_at: now,
        });
        if is_new {
            self.training
                .lock()
                .map_err(|_| AppError::Internal)?
                .insert(user.id, empty_training(user.id));
        }
        *guard = Some(user.clone());
        Ok(UpsertedUser { user, is_new })
    }
    async fn find_user(&self, id: Uuid) -> Result<Option<User>, AppError> {
        Ok(self
            .user
            .lock()
            .map_err(|_| AppError::Internal)?
            .clone()
            .filter(|user| user.id == id))
    }
    async fn update_display_name(&self, id: Uuid, name: &str) -> Result<User, AppError> {
        let mut guard = self.user.lock().map_err(|_| AppError::Internal)?;
        let user = guard
            .as_mut()
            .filter(|user| user.id == id)
            .ok_or(AppError::NotFound)?;
        user.display_name = name.into();
        Ok(user.clone())
    }
    async fn get_training_profile(&self, id: Uuid) -> Result<TrainingProfile, AppError> {
        self.training
            .lock()
            .map_err(|_| AppError::Internal)?
            .get(&id)
            .cloned()
            .ok_or(AppError::NotFound)
    }
    async fn put_training_profile(
        &self,
        profile: &TrainingProfile,
    ) -> Result<TrainingProfile, AppError> {
        self.training
            .lock()
            .map_err(|_| AppError::Internal)?
            .insert(profile.user_id, profile.clone());
        Ok(profile.clone())
    }
    async fn create_session(
        &self,
        user_id: Uuid,
        hash: &str,
        _: DateTime<Utc>,
    ) -> Result<(), AppError> {
        self.sessions
            .lock()
            .map_err(|_| AppError::Internal)?
            .insert(hash.into(), user_id);
        Ok(())
    }
    async fn rotate_session(
        &self,
        old: &str,
        new: &str,
        _: DateTime<Utc>,
    ) -> Result<Option<RotatedSession>, AppError> {
        let mut sessions = self.sessions.lock().map_err(|_| AppError::Internal)?;
        Ok(sessions.remove(old).map(|user_id| {
            sessions.insert(new.into(), user_id);
            RotatedSession { user_id }
        }))
    }
    async fn revoke_session(&self, user_id: Uuid, hash: &str) -> Result<bool, AppError> {
        let mut sessions = self.sessions.lock().map_err(|_| AppError::Internal)?;
        Ok(matches!(sessions.get(hash), Some(id) if *id == user_id)
            && sessions.remove(hash).is_some())
    }
    async fn ping(&self) -> Result<(), AppError> {
        Ok(())
    }
}

fn empty_training(user_id: Uuid) -> TrainingProfile {
    TrainingProfile {
        user_id,
        age: None,
        sex: None,
        height_cm: None,
        weight_kg: None,
        experience_level: None,
        goal: None,
        workouts_per_week: None,
        updated_at: Utc::now(),
    }
}

#[tokio::test]
async fn login_is_idempotent_and_refresh_is_single_use() {
    let repository: Arc<dyn AccountRepository> = Arc::new(MemoryRepository::new());
    let tokens: Arc<dyn AccessTokenProvider> = Arc::new(
        JwtTokenProvider::new(&"x".repeat(32), "issuer".into(), "audience".into(), 900)
            .unwrap_or_else(|error| panic!("{error}")),
    );
    let service = AuthService::new(repository, Arc::new(StubVerifier), tokens, 3600)
        .unwrap_or_else(|error| panic!("{error}"));
    let now = Utc::now();
    let first = service
        .telegram_login("signed", now)
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    let second = service
        .telegram_login("signed", now)
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(first.is_new_user);
    assert!(!second.is_new_user);
    assert_eq!(first.user.id, second.user.id);
    let rotated = service
        .refresh(&first.refresh_token, now)
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(service.refresh(&first.refresh_token, now).await.is_err());
    assert!(service
        .logout(first.user.id, &rotated.refresh_token)
        .await
        .is_ok());
}

#[tokio::test]
async fn profile_facade_validates_and_computes_completion() {
    let repository: Arc<dyn AccountRepository> = Arc::new(MemoryRepository::new());
    let created = repository
        .upsert_telegram_user(&VerifiedTelegramUser {
            telegram_id: 1,
            username: None,
            display_name: "Спортсмен".into(),
            avatar_url: None,
        })
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    let facade = ProfileFacade::new(repository);
    assert!(
        !facade
            .get_me(created.user.id)
            .await
            .unwrap_or_else(|error| panic!("{error}"))
            .training_profile_completed
    );
    assert!(facade
        .update_display_name(created.user.id, "   ")
        .await
        .is_err());
    let mut invalid = empty_training(created.user.id);
    invalid.age = Some(13);
    assert!(facade.put_training_profile(invalid).await.is_err());
}
