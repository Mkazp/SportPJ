use std::sync::Arc;

use axum::{
    extract::{DefaultBodyLimit, FromRequestParts, State},
    http::{header::AUTHORIZATION, request::Parts, HeaderValue, Method, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use tower_http::{
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};
use uuid::Uuid;

use crate::{
    adapters::http::ApiError,
    application::{AuthService, ProfileFacade},
    domain::{AppError, ExperienceLevel, Sex, TrainingGoal, TrainingProfile},
    ports::{AccessTokenProvider, AccountRepository},
};

#[derive(Clone)]
pub struct AppState {
    pub auth: Arc<AuthService>,
    pub profile: Arc<ProfileFacade>,
    pub repository: Arc<dyn AccountRepository>,
    pub tokens: Arc<dyn AccessTokenProvider>,
}

pub fn router(state: AppState, allowed_origins: &[String]) -> Result<Router, AppError> {
    router_with_service_key(state, allowed_origins, None)
}

pub fn router_with_service_key(
    state: AppState,
    allowed_origins: &[String],
    service_key: Option<String>,
) -> Result<Router, AppError> {
    let mut cors = CorsLayer::new()
        .allow_methods([Method::GET, Method::POST, Method::PATCH, Method::PUT])
        .allow_headers([AUTHORIZATION, axum::http::header::CONTENT_TYPE]);
    if allowed_origins.iter().any(|v| v == "*") {
        cors = cors.allow_origin(Any);
    } else {
        let origins = allowed_origins
            .iter()
            .map(|origin| HeaderValue::from_str(origin).map_err(|_| AppError::Internal))
            .collect::<Result<Vec<_>, _>>()?;
        cors = cors.allow_origin(origins);
    }
    Ok(Router::new()
        .route("/api/v1/auth/telegram", post(telegram_login))
        .route("/api/v1/auth/refresh", post(refresh))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/users/me", get(get_me).patch(update_me))
        .route(
            "/api/v1/users/me/training-profile",
            get(get_training_profile).put(put_training_profile),
        )
        .route("/api/v1/health/live", get(liveness))
        .route("/api/v1/health/ready", get(readiness))
        .route("/api/v2/auth/telegram", post(telegram_login))
        .route("/api/v2/auth/refresh", post(refresh))
        .route("/api/v2/auth/logout", post(logout))
        .route("/api/v2/users/me", get(get_me).patch(update_me))
        .route(
            "/api/v2/users/me/training-profile",
            get(get_training_profile).put(put_training_profile),
        )
        .with_state(state.clone())
        .merge(super::v2::router(state, service_key))
        .layer(DefaultBodyLimit::max(16_384))
        .layer(cors)
        .layer(TraceLayer::new_for_http()))
}

#[derive(Clone, Copy)]
struct AuthUser(Uuid);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or(ApiError(AppError::Unauthorized))?;
        let token = header
            .strip_prefix("Bearer ")
            .filter(|value| !value.is_empty())
            .ok_or(ApiError(AppError::Unauthorized))?;
        state
            .tokens
            .verify(token, Utc::now())
            .map(AuthUser)
            .map_err(ApiError)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TelegramLoginRequest {
    init_data: String,
}

async fn telegram_login(
    State(state): State<AppState>,
    payload: Result<Json<TelegramLoginRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<impl IntoResponse, ApiError> {
    let Json(payload) =
        payload.map_err(|error| ApiError(AppError::BadRequest(error.body_text())))?;
    let result = state
        .auth
        .telegram_login(&payload.init_data, Utc::now())
        .await?;
    Ok((StatusCode::OK, Json(result)))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RefreshRequest {
    refresh_token: String,
}

async fn refresh(
    State(state): State<AppState>,
    payload: Result<Json<RefreshRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<impl IntoResponse, ApiError> {
    let Json(payload) =
        payload.map_err(|error| ApiError(AppError::BadRequest(error.body_text())))?;
    Ok(Json(
        state
            .auth
            .refresh(&payload.refresh_token, Utc::now())
            .await?,
    ))
}

async fn logout(
    State(state): State<AppState>,
    AuthUser(user_id): AuthUser,
    payload: Result<Json<RefreshRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<StatusCode, ApiError> {
    let Json(payload) =
        payload.map_err(|error| ApiError(AppError::BadRequest(error.body_text())))?;
    state.auth.logout(user_id, &payload.refresh_token).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_me(
    State(state): State<AppState>,
    AuthUser(user_id): AuthUser,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(state.profile.get_me(user_id).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct UpdateMeRequest {
    display_name: String,
}

async fn update_me(
    State(state): State<AppState>,
    AuthUser(user_id): AuthUser,
    payload: Result<Json<UpdateMeRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<impl IntoResponse, ApiError> {
    let Json(payload) =
        payload.map_err(|error| ApiError(AppError::BadRequest(error.body_text())))?;
    Ok(Json(
        state
            .profile
            .update_display_name(user_id, &payload.display_name)
            .await?,
    ))
}

async fn get_training_profile(
    State(state): State<AppState>,
    AuthUser(user_id): AuthUser,
) -> Result<impl IntoResponse, ApiError> {
    Ok(Json(state.profile.get_training_profile(user_id).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TrainingProfileRequest {
    age: Option<i16>,
    sex: Option<Sex>,
    height_cm: Option<i16>,
    #[serde(default, with = "rust_decimal::serde::float_option")]
    weight_kg: Option<Decimal>,
    experience_level: Option<ExperienceLevel>,
    goal: Option<TrainingGoal>,
    workouts_per_week: Option<i16>,
}

async fn put_training_profile(
    State(state): State<AppState>,
    AuthUser(user_id): AuthUser,
    payload: Result<Json<TrainingProfileRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<impl IntoResponse, ApiError> {
    let Json(input) = payload.map_err(|error| ApiError(AppError::BadRequest(error.body_text())))?;
    let profile = TrainingProfile {
        user_id,
        age: input.age,
        sex: input.sex,
        height_cm: input.height_cm,
        weight_kg: input.weight_kg,
        experience_level: input.experience_level,
        goal: input.goal,
        workouts_per_week: input.workouts_per_week,
        updated_at: Utc::now(),
    };
    Ok(Json(state.profile.put_training_profile(profile).await?))
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
}

async fn liveness() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "accounts-service",
    })
}

async fn readiness(State(state): State<AppState>) -> impl IntoResponse {
    match state.repository.ping().await {
        Ok(()) => (
            StatusCode::OK,
            Json(HealthResponse {
                status: "ready",
                service: "accounts-service",
            }),
        ),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(HealthResponse {
                status: "unavailable",
                service: "accounts-service",
            }),
        ),
    }
}
