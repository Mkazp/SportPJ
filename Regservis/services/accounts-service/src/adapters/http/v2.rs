use super::{handlers::AppState, ApiError};
use crate::domain::{AppError, CreatorProfile, User, UserStatus};
use axum::{
    extract::{Path, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::Sha256;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone)]
struct V2State {
    base: AppState,
    key: Option<Arc<str>>,
}

pub fn router(state: AppState, service_key: Option<String>) -> Router {
    Router::new()
        .route(
            "/api/v2/users/me/creator-profile",
            get(my_creator).put(save_creator),
        )
        .route("/api/v2/users/{id}/creator", get(public_creator))
        .route("/api/v2/internal/auth/introspect", post(introspect))
        .with_state(V2State {
            base: state,
            key: service_key.map(Arc::from),
        })
}

async fn active(state: &AppState, headers: &HeaderMap) -> Result<User, ApiError> {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or(AppError::Unauthorized)?;
    let id = state.tokens.verify(token, Utc::now())?;
    let user = state
        .repository
        .find_user(id)
        .await?
        .ok_or(AppError::Unauthorized)?;
    if user.status != UserStatus::Active {
        return Err(AppError::Forbidden.into());
    }
    Ok(user)
}

async fn my_creator(
    State(state): State<V2State>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let user = active(&state.base, &headers).await?;
    Ok(Json(
        json!({"userId":user.id,"displayName":user.display_name,"avatarUrl":user.avatar_url,"creatorProfile":state.base.repository.creator_profile(user.id).await?}),
    ))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreatorInput {
    headline: String,
    bio: String,
}

async fn save_creator(
    State(state): State<V2State>,
    headers: HeaderMap,
    input: Result<Json<CreatorInput>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<CreatorProfile>, ApiError> {
    let user = active(&state.base, &headers).await?;
    let Json(input) =
        input.map_err(|_| AppError::BadRequest("expected headline and bio".into()))?;
    let profile = CreatorProfile {
        user_id: user.id,
        headline: input.headline.trim().into(),
        bio: input.bio.trim().into(),
        updated_at: Utc::now(),
    };
    profile.validate()?;
    Ok(Json(
        state.base.repository.save_creator_profile(&profile).await?,
    ))
}

async fn public_creator(
    State(state): State<V2State>,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let user = state
        .base
        .repository
        .find_user(id)
        .await?
        .filter(|u| u.status == UserStatus::Active)
        .ok_or(AppError::NotFound)?;
    Ok(Json(
        json!({"userId":id,"displayName":user.display_name,"avatarUrl":user.avatar_url,"creatorProfile":state.base.repository.creator_profile(id).await?}),
    ))
}

pub fn same_secret(expected: &str, supplied: &str) -> bool {
    let Ok(mut a) = Hmac::<Sha256>::new_from_slice(expected.as_bytes()) else {
        return false;
    };
    a.update(b"smart-strength-service-auth");
    let Ok(mut b) = Hmac::<Sha256>::new_from_slice(supplied.as_bytes()) else {
        return false;
    };
    b.update(b"smart-strength-service-auth");
    b.verify_slice(&a.finalize().into_bytes()).is_ok()
}

async fn introspect(
    State(state): State<V2State>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let key = state
        .key
        .as_deref()
        .filter(|v| v.len() >= 32)
        .ok_or(AppError::Unavailable)?;
    let supplied = headers
        .get("x-service-key")
        .and_then(|v| v.to_str().ok())
        .ok_or(AppError::Unauthorized)?;
    if !same_secret(key, supplied) {
        return Err(AppError::Unauthorized.into());
    }
    let user = active(&state.base, &headers).await?;
    Ok(Json(
        json!({"userId":user.id,"telegramId":user.telegram_id,"displayName":user.display_name,"avatarUrl":user.avatar_url,"status":"active"}),
    ))
}
