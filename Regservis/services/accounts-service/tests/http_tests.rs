use std::sync::Arc;

use accounts_service::{
    adapters::http::{router, AppState},
    application::{AuthService, JwtTokenProvider, ProfileFacade},
    domain::{AppError, RotatedSession, TrainingProfile, UpsertedUser, User, VerifiedTelegramUser},
    ports::{AccessTokenProvider, AccountRepository, TelegramVerifier},
};
use async_trait::async_trait;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use chrono::{DateTime, Utc};
use tower::ServiceExt;
use uuid::Uuid;

struct NoopRepository;

#[async_trait]
impl AccountRepository for NoopRepository {
    async fn upsert_telegram_user(
        &self,
        _: &VerifiedTelegramUser,
    ) -> Result<UpsertedUser, AppError> {
        Err(AppError::Internal)
    }
    async fn find_user(&self, _: Uuid) -> Result<Option<User>, AppError> {
        Ok(None)
    }
    async fn update_display_name(&self, _: Uuid, _: &str) -> Result<User, AppError> {
        Err(AppError::NotFound)
    }
    async fn get_training_profile(&self, _: Uuid) -> Result<TrainingProfile, AppError> {
        Err(AppError::NotFound)
    }
    async fn put_training_profile(&self, _: &TrainingProfile) -> Result<TrainingProfile, AppError> {
        Err(AppError::Internal)
    }
    async fn create_session(&self, _: Uuid, _: &str, _: DateTime<Utc>) -> Result<(), AppError> {
        Err(AppError::Internal)
    }
    async fn rotate_session(
        &self,
        _: &str,
        _: &str,
        _: DateTime<Utc>,
    ) -> Result<Option<RotatedSession>, AppError> {
        Ok(None)
    }
    async fn revoke_session(&self, _: Uuid, _: &str) -> Result<bool, AppError> {
        Ok(false)
    }
    async fn ping(&self) -> Result<(), AppError> {
        Ok(())
    }
}

struct NoopVerifier;

#[async_trait]
impl TelegramVerifier for NoopVerifier {
    async fn verify(&self, _: &str, _: DateTime<Utc>) -> Result<VerifiedTelegramUser, AppError> {
        Err(AppError::Unauthorized)
    }
}

fn test_app() -> (axum::Router, Arc<dyn AccessTokenProvider>) {
    let repository: Arc<dyn AccountRepository> = Arc::new(NoopRepository);
    let tokens: Arc<dyn AccessTokenProvider> = Arc::new(
        JwtTokenProvider::new(&"t".repeat(32), "issuer".into(), "audience".into(), 900)
            .unwrap_or_else(|error| panic!("{error}")),
    );
    let auth = Arc::new(
        AuthService::new(
            repository.clone(),
            Arc::new(NoopVerifier),
            tokens.clone(),
            3600,
        )
        .unwrap_or_else(|error| panic!("{error}")),
    );
    let app = router(
        AppState {
            auth,
            profile: Arc::new(ProfileFacade::new(repository.clone())),
            repository,
            tokens: tokens.clone(),
        },
        &[],
    )
    .unwrap_or_else(|error| panic!("{error}"));
    (app, tokens)
}

#[tokio::test]
async fn protected_route_requires_bearer_token() {
    let (app, _) = test_app();
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/users/me")
                .body(Body::empty())
                .unwrap_or_else(|error| panic!("{error}")),
        )
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn invalid_training_profile_returns_422_before_persistence() {
    let (app, tokens) = test_app();
    let token = tokens
        .issue(Uuid::from_u128(1), Utc::now())
        .unwrap_or_else(|error| panic!("{error}"));
    let response = app
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/v1/users/me/training-profile")
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(r#"{"age":13}"#))
                .unwrap_or_else(|error| panic!("{error}")),
        )
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}
