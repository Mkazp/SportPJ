use accounts_service::{
    adapters::postgres::PostgresAccountRepository, application::hash_refresh_token,
    domain::VerifiedTelegramUser, ports::AccountRepository,
};
use chrono::{Duration, Utc};
use sqlx::PgPool;

#[sqlx::test]
#[ignore = "requires an isolated PostgreSQL server; CI runs ignored tests"]
async fn migration_user_uniqueness_and_session_rotation(pool: PgPool) {
    let repository = PostgresAccountRepository::from_pool(pool);
    let input = VerifiedTelegramUser {
        telegram_id: 1,
        username: Some("athlete".into()),
        display_name: "Athlete".into(),
        avatar_url: None,
    };
    let (first, second) = tokio::join!(
        repository.upsert_telegram_user(&input),
        repository.upsert_telegram_user(&input)
    );
    let first = first.unwrap_or_else(|error| panic!("{error}"));
    let second = second.unwrap_or_else(|error| panic!("{error}"));
    assert_ne!(first.is_new, second.is_new);
    assert_eq!(first.user.id, second.user.id);
    let creator = accounts_service::domain::CreatorProfile {
        user_id: first.user.id,
        headline: "Тренер".into(),
        bio: "Силовые тренировки".into(),
        updated_at: Utc::now(),
    };
    repository
        .save_creator_profile(&creator)
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        repository
            .creator_profile(first.user.id)
            .await
            .unwrap_or_else(|error| panic!("{error}"))
            .map(|p| p.headline),
        Some("Тренер".into())
    );

    let old_hash = hash_refresh_token(&"a".repeat(64));
    let new_hash = hash_refresh_token(&"b".repeat(64));
    repository
        .create_session(first.user.id, &old_hash, Utc::now() + Duration::hours(1))
        .await
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(repository
        .rotate_session(&old_hash, &new_hash, Utc::now() + Duration::hours(1))
        .await
        .unwrap_or_else(|error| panic!("{error}"))
        .is_some());
    assert!(repository
        .rotate_session(
            &old_hash,
            &hash_refresh_token(&"c".repeat(64)),
            Utc::now() + Duration::hours(1)
        )
        .await
        .unwrap_or_else(|error| panic!("{error}"))
        .is_none());
}
