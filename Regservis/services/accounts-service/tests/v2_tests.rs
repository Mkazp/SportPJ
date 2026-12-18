use accounts_service::{
    adapters::http::{router_with_service_key, AppState},
    application::{AuthService, JwtTokenProvider, ProfileFacade},
    domain::{
        AppError, CreatorProfile, RotatedSession, TrainingProfile, UpsertedUser, User, UserStatus,
        VerifiedTelegramUser,
    },
    ports::{AccessTokenProvider, AccountRepository, TelegramVerifier},
};
use async_trait::async_trait;
use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
};
use chrono::{DateTime, Utc};
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;

struct Repo {
    user: User,
}
#[async_trait]
impl AccountRepository for Repo {
    async fn upsert_telegram_user(
        &self,
        _: &VerifiedTelegramUser,
    ) -> Result<UpsertedUser, AppError> {
        Err(AppError::Internal)
    }
    async fn find_user(&self, id: Uuid) -> Result<Option<User>, AppError> {
        Ok((id == self.user.id).then(|| self.user.clone()))
    }
    async fn update_display_name(&self, _: Uuid, _: &str) -> Result<User, AppError> {
        Err(AppError::NotFound)
    }
    async fn get_training_profile(&self, _: Uuid) -> Result<TrainingProfile, AppError> {
        Err(AppError::NotFound)
    }
    async fn put_training_profile(&self, _: &TrainingProfile) -> Result<TrainingProfile, AppError> {
        Err(AppError::NotFound)
    }
    async fn create_session(&self, _: Uuid, _: &str, _: DateTime<Utc>) -> Result<(), AppError> {
        Ok(())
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
struct Verifier;
#[async_trait]
impl TelegramVerifier for Verifier {
    async fn verify(&self, _: &str, _: DateTime<Utc>) -> Result<VerifiedTelegramUser, AppError> {
        Err(AppError::Unauthorized)
    }
}

fn app(blocked: bool) -> (axum::Router, String, Uuid) {
    let id = Uuid::from_u128(1);
    let now = Utc::now();
    let repo: Arc<dyn AccountRepository> = Arc::new(Repo {
        user: User {
            id,
            telegram_id: 1,
            username: None,
            display_name: "Автор".into(),
            avatar_url: None,
            status: if blocked {
                UserStatus::Blocked
            } else {
                UserStatus::Active
            },
            created_at: now,
            updated_at: now,
        },
    });
    let tokens: Arc<dyn AccessTokenProvider> = Arc::new(
        JwtTokenProvider::new(&"j".repeat(32), "issuer".into(), "audience".into(), 900)
            .unwrap_or_else(|error| panic!("{error}")),
    );
    let token = tokens.issue(id, now).unwrap_or_else(|error| panic!("{error}"));
    let state = AppState {
        auth: Arc::new(
            AuthService::new(repo.clone(), Arc::new(Verifier), tokens.clone(), 3600)
                .unwrap_or_else(|error| panic!("{error}")),
        ),
        profile: Arc::new(ProfileFacade::new(repo.clone())),
        repository: repo,
        tokens,
    };
    (
        router_with_service_key(
            state,
            &["http://a.test".into(), "http://b.test".into()],
            Some("s".repeat(32)),
        )
        .unwrap_or_else(|error| panic!("{error}")),
        token,
        id,
    )
}
#[tokio::test]
async fn introspection_requires_service_key_and_rejects_blocked_users() {
    for blocked in [false, true] {
        let (app, token, _) = app(blocked);
        for key in [None, Some("wrong".into()), Some("s".repeat(32))] {
            let mut r = Request::builder()
                .method("POST")
                .uri("/api/v2/internal/auth/introspect")
                .header("authorization", format!("Bearer {token}"));
            if let Some(k) = &key {
                r = r.header("x-service-key", k);
            }
            let response = app
                .clone()
                .oneshot(r.body(Body::empty()).unwrap_or_else(|error| panic!("{error}")))
                .await
                .unwrap_or_else(|error| panic!("{error}"));
            let expected = if key.as_deref() != Some(&"s".repeat(32)) {
                StatusCode::UNAUTHORIZED
            } else if blocked {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::OK
            };
            assert_eq!(response.status(), expected);
        }
    }
}
#[tokio::test]
async fn public_creator_hides_telegram_id_and_cors_accepts_multiple_origins() {
    let (app, _, id) = app(false);
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v2/users/{id}/creator"))
                .body(Body::empty())
                .unwrap_or_else(|error| panic!("{error}")),
        )
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 8192)
            .await
            .unwrap_or_else(|error| panic!("{error}")),
    )
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(body.get("telegramId").is_none());
    assert_eq!(body["displayName"], "Автор");
    for origin in ["http://a.test", "http://b.test"] {
        let r = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("OPTIONS")
                    .uri("/api/v2/auth/telegram")
                    .header("origin", origin)
                    .header("access-control-request-method", "POST")
                    .body(Body::empty())
                    .unwrap_or_else(|error| panic!("{error}")),
            )
            .await
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(r.headers()["access-control-allow-origin"], origin);
    }
}
#[test]
fn creator_bio_limits() {
    let profile = CreatorProfile {
        user_id: Uuid::from_u128(1),
        headline: "Автор".into(),
        bio: "а".repeat(2001),
        updated_at: Utc::now(),
    };
    assert!(profile.validate().is_err());
}
