use crate::{
    config::Config,
    domain::{self, CourseInput},
    error::Error,
    media, payments,
    ports::{Accounts, Identity, Telegram},
    repository::{Course, Lesson, Repository},
};
use axum::{
    body::Body,
    extract::{DefaultBodyLimit, FromRequest, Path, Query, Request, State},
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use std::sync::Arc;
use tower::ServiceExt;
use tower_http::{
    cors::{Any, CorsLayer},
    services::ServeFile,
};
use uuid::Uuid;

#[derive(Clone)]
pub struct AppState {
    pub repo: Repository,
    pub accounts: Arc<dyn Accounts>,
    pub telegram: Arc<dyn Telegram>,
    pub config: Arc<Config>,
}
pub struct ApiJson<T>(pub T);
impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = Error;
    async fn from_request(request: Request, state: &S) -> Result<Self, Error> {
        Json::<T>::from_request(request, state)
            .await
            .map(|Json(v)| Self(v))
            .map_err(|_| Error::BadRequest)
    }
}
pub fn router(state: AppState) -> Result<Router, Error> {
    let mut cors = CorsLayer::new()
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::OPTIONS,
            Method::HEAD,
            Method::DELETE,
        ])
        .allow_headers([
            header::AUTHORIZATION,
            header::CONTENT_TYPE,
            header::RANGE,
            header::HeaderName::from_static("idempotency-key"),
        ])
        .expose_headers([
            header::CONTENT_RANGE,
            header::ACCEPT_RANGES,
            header::CONTENT_LENGTH,
        ]);
    if state.config.origins.iter().any(|v| v == "*") {
        cors = cors.allow_origin(Any);
    } else {
        let origins = state
            .config
            .origins
            .iter()
            .map(|s| s.parse::<HeaderValue>().map_err(|_| Error::Internal))
            .collect::<Result<Vec<_>, _>>()?;
        cors = cors.allow_origin(origins);
    }
    Ok(Router::new()
        .route("/api/v1/marketplace/health/live", get(live))
        .route("/api/v1/marketplace/health/ready", get(ready))
        .route("/api/v1/marketplace/courses", get(catalog))
        .route("/api/v1/marketplace/courses/{id}", get(course))
        .route(
            "/api/v1/marketplace/creator/courses",
            get(own_courses).post(create),
        )
        .route("/api/v1/marketplace/creator/courses/{id}", put(update))
        .route(
            "/api/v1/marketplace/creator/lessons/{id}",
            put(edit_lesson).delete(delete_lesson),
        )
        .route(
            "/api/v1/marketplace/creator/courses/{id}/lessons",
            post(add_lesson),
        )
        .route(
            "/api/v1/marketplace/creator/lessons/{id}/video",
            put(upload),
        )
        .route(
            "/api/v1/marketplace/creator/courses/{id}/publish",
            post(publish),
        )
        .route(
            "/api/v1/marketplace/creator/courses/{id}/archive",
            post(archive),
        )
        .route("/api/v1/marketplace/lessons/{id}/playback", post(playback))
        .route("/api/v1/marketplace/lessons/{id}/video", get(video))
        .route("/api/v1/marketplace/courses/{id}/checkout", post(checkout))
        .route("/api/v1/marketplace/orders/{id}", get(order))
        .route("/api/v1/marketplace/me/library", get(library))
        .route("/api/v1/marketplace/creator/sales", get(sales))
        .route("/api/v1/marketplace/telegram/webhook", post(webhook))
        .fallback(|| async { Error::NotFound })
        .layer(DefaultBodyLimit::max(32_768))
        .layer(cors)
        .with_state(state))
}
async fn optional_identity(s: &AppState, h: &HeaderMap) -> Result<Option<Identity>, Error> {
    match h.get(header::AUTHORIZATION) {
        None => Ok(None),
        Some(v) => {
            let token = v
                .to_str()
                .ok()
                .and_then(|v| v.strip_prefix("Bearer "))
                .filter(|v| !v.is_empty())
                .ok_or(Error::Unauthorized)?;
            Ok(Some(s.accounts.verify(token).await?))
        }
    }
}
async fn identity(s: &AppState, h: &HeaderMap) -> Result<Identity, Error> {
    optional_identity(s, h).await?.ok_or(Error::Unauthorized)
}
async fn live() -> Json<Value> {
    Json(json!({"status":"ok","service":"marketplace-service"}))
}
async fn ready(State(s): State<AppState>) -> Response {
    let db = sqlx::query("SELECT 1").execute(&s.repo.pool).await.is_ok();
    let accounts = s.accounts.ready().await.is_ok();
    if db && accounts && s.config.media_dir.is_dir() {
        (
            StatusCode::OK,
            Json(json!({"status":"ready","service":"marketplace-service"})),
        )
            .into_response()
    } else {
        Error::Unavailable.into_response()
    }
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    q: Option<String>,
    category: Option<String>,
    level: Option<String>,
    author_id: Option<Uuid>,
    limit: Option<i64>,
    offset: Option<i64>,
}
impl Page {
    fn bounds(&self) -> Result<(i64, i64), Error> {
        let l = self.limit.unwrap_or(20);
        let o = self.offset.unwrap_or(0);
        if !(1..=100).contains(&l)
            || !(0..=10000).contains(&o)
            || self.q.as_ref().is_some_and(|q| q.chars().count() > 120)
        {
            return Err(Error::BadRequest);
        }
        Ok((l, o))
    }
}
fn page_json(mut courses: Vec<Course>, limit: i64, offset: i64) -> Json<Value> {
    let more = courses.len() > limit as usize;
    courses.truncate(limit as usize);
    Json(json!({"items":courses,"limit":limit,"offset":offset,"hasMore":more}))
}
async fn catalog(
    State(s): State<AppState>,
    query: Result<Query<Page>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<Value>, Error> {
    let Query(p) = query.map_err(|_| Error::BadRequest)?;
    let (l, o) = p.bounds()?;
    Ok(page_json(
        s.repo
            .catalog(
                p.q.as_deref(),
                p.category.as_deref(),
                p.level.as_deref(),
                p.author_id,
                l + 1,
                o,
            )
            .await?,
        l,
        o,
    ))
}
async fn own_courses(
    State(s): State<AppState>,
    h: HeaderMap,
    query: Result<Query<Page>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<Value>, Error> {
    let u = identity(&s, &h).await?;
    let Query(p) = query.map_err(|_| Error::BadRequest)?;
    let (l, o) = p.bounds()?;
    Ok(page_json(
        s.repo.own_courses(u.user_id, l + 1, o).await?,
        l,
        o,
    ))
}
async fn library(
    State(s): State<AppState>,
    h: HeaderMap,
    query: Result<Query<Page>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<Value>, Error> {
    let u = identity(&s, &h).await?;
    let Query(p) = query.map_err(|_| Error::BadRequest)?;
    let (l, o) = p.bounds()?;
    Ok(page_json(s.repo.library(u.user_id, l + 1, o).await?, l, o))
}
async fn course(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    h: HeaderMap,
) -> Result<Json<Value>, Error> {
    let c = s.repo.course(id).await?;
    let u = optional_identity(&s, &h).await?;
    let viewer = u.map(|u| u.user_id);
    let purchased = if let Some(v) = viewer {
        s.repo.purchased(id, v).await?
    } else {
        false
    };
    if c.status != "published" && viewer != Some(c.author_id) && !purchased {
        return Err(Error::NotFound);
    }
    let lessons = s.repo.lessons(id).await?;
    let items = lessons
        .iter()
        .map(|l| {
            let mut v = serde_json::to_value(l).unwrap_or(Value::Null);
            v["canWatch"] = json!(domain::can_watch(
                &c.status,
                c.price_xtr,
                l.is_preview,
                c.author_id,
                viewer,
                purchased
            ));
            v
        })
        .collect::<Vec<_>>();
    Ok(Json(
        json!({"course":c,"lessons":items,"isPurchased":purchased}),
    ))
}
async fn create(
    State(s): State<AppState>,
    h: HeaderMap,
    ApiJson(input): ApiJson<CourseInput>,
) -> Result<(StatusCode, Json<Course>), Error> {
    let u = identity(&s, &h).await?;
    Ok((
        StatusCode::CREATED,
        Json(s.repo.create(u.user_id, &input).await?),
    ))
}
async fn update(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    h: HeaderMap,
    ApiJson(input): ApiJson<CourseInput>,
) -> Result<Json<Course>, Error> {
    let u = identity(&s, &h).await?;
    Ok(Json(s.repo.update(id, u.user_id, &input).await?))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LessonInput {
    title: String,
    position: i32,
    is_preview: bool,
}
async fn add_lesson(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    h: HeaderMap,
    ApiJson(input): ApiJson<LessonInput>,
) -> Result<(StatusCode, Json<Lesson>), Error> {
    let u = identity(&s, &h).await?;
    Ok((
        StatusCode::CREATED,
        Json(
            s.repo
                .add_lesson(
                    id,
                    u.user_id,
                    &input.title,
                    input.position,
                    input.is_preview,
                )
                .await?,
        ),
    ))
}
async fn upload(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    h: HeaderMap,
    body: Body,
) -> Result<Json<Lesson>, Error> {
    let u = identity(&s, &h).await?;
    let l = s.repo.lesson(id).await?;
    let c = s.repo.course(l.course_id).await?;
    if c.author_id != u.user_id {
        return Err(Error::Forbidden);
    }
    if c.status != "draft" || l.video_key.is_some() {
        return Err(Error::Conflict(
            "only empty draft lessons accept video".into(),
        ));
    }
    if h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()) != Some("video/mp4") {
        return Err(Error::Validation(
            "Content-Type must be video/mp4; send the raw binary file".into(),
        ));
    }
    if h.get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .is_some_and(|v| v > s.config.max_upload_bytes)
    {
        return Err(Error::TooLarge);
    }
    let (key, duration, size) = media::upload(&s.config, body).await?;
    match s.repo.save_video(id, u.user_id, key, duration, size).await {
        Ok(l) => Ok(Json(l)),
        Err(e) => {
            let _ = tokio::fs::remove_file(media::path(&s.config.media_dir, key)).await;
            Err(e)
        }
    }
}
async fn edit_lesson(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    h: HeaderMap,
    ApiJson(input): ApiJson<LessonInput>,
) -> Result<Json<Lesson>, Error> {
    let u = identity(&s, &h).await?;
    Ok(Json(
        s.repo
            .edit_lesson(
                id,
                u.user_id,
                &input.title,
                input.position,
                input.is_preview,
            )
            .await?,
    ))
}
async fn delete_lesson(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    h: HeaderMap,
) -> Result<StatusCode, Error> {
    let u = identity(&s, &h).await?;
    if let Some(key) = s.repo.delete_lesson(id, u.user_id).await? {
        let _ = tokio::fs::remove_file(media::path(&s.config.media_dir, key)).await;
    }
    Ok(StatusCode::NO_CONTENT)
}
async fn publish(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    h: HeaderMap,
) -> Result<Json<Course>, Error> {
    let u = identity(&s, &h).await?;
    Ok(Json(s.repo.publish(id, u.user_id).await?))
}
async fn archive(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    h: HeaderMap,
) -> Result<Json<Course>, Error> {
    let u = identity(&s, &h).await?;
    Ok(Json(s.repo.archive(id, u.user_id).await?))
}
async fn authorize_lesson(s: &AppState, id: Uuid, viewer: Option<Uuid>) -> Result<Lesson, Error> {
    let l = s.repo.lesson(id).await?;
    let c = s.repo.course(l.course_id).await?;
    let purchased = if let Some(v) = viewer {
        s.repo.purchased(c.id, v).await?
    } else {
        false
    };
    if !domain::can_watch(
        &c.status,
        c.price_xtr,
        l.is_preview,
        c.author_id,
        viewer,
        purchased,
    ) {
        return Err(Error::Forbidden);
    }
    if l.video_key.is_none() {
        return Err(Error::NotFound);
    }
    Ok(l)
}
async fn playback(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    h: HeaderMap,
) -> Result<Json<Value>, Error> {
    let viewer = optional_identity(&s, &h).await?.map(|v| v.user_id);
    authorize_lesson(&s, id, viewer).await?;
    let ticket = media::sign(&s.config.playback_secret, id, viewer)?;
    Ok(Json(
        json!({"url":format!("{}/api/v1/marketplace/lessons/{id}/video?ticket={ticket}",s.config.public_url),"expiresIn":300,"contentType":"video/mp4"}),
    ))
}
#[derive(Deserialize)]
struct VideoQuery {
    ticket: String,
}
async fn video(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    query: Result<Query<VideoQuery>, axum::extract::rejection::QueryRejection>,
    request: Request,
) -> Result<Response, Error> {
    let Query(q) = query.map_err(|_| Error::Unauthorized)?;
    let ticket = media::verify(&s.config.playback_secret, &q.ticket, id)?;
    let l = authorize_lesson(&s, id, ticket.viewer).await?;
    let key = l.video_key.ok_or(Error::NotFound)?;
    let mut r = ServeFile::new(media::path(&s.config.media_dir, key))
        .oneshot(request)
        .await
        .map_err(|_| Error::Internal)?
        .into_response();
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-store"),
    );
    r.headers_mut().insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    r.headers_mut().insert(
        header::HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    Ok(r)
}
async fn checkout(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    h: HeaderMap,
) -> Result<Json<Value>, Error> {
    let u = identity(&s, &h).await?;
    let key = h
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| Uuid::parse_str(v).ok())
        .ok_or(Error::BadRequest)?;
    let mut order = s
        .repo
        .new_order(id, u.user_id, u.telegram_id, key, s.config.fee_bps)
        .await?;
    if order.status == "pending" && order.invoice_link.is_none() {
        let url = s.telegram.invoice(&order).await?;
        order = s.repo.invoice(order.id, &url).await?;
    }
    Ok(Json(json!({"order":order,"currency":"XTR"})))
}
async fn order(
    State(s): State<AppState>,
    Path(id): Path<Uuid>,
    h: HeaderMap,
) -> Result<Json<Value>, Error> {
    let u = identity(&s, &h).await?;
    let o = s.repo.order(id).await?;
    if o.buyer_id != u.user_id {
        return Err(Error::NotFound);
    }
    Ok(Json(json!({"order":o,"currency":"XTR"})))
}
async fn sales(
    State(s): State<AppState>,
    h: HeaderMap,
    query: Result<Query<Page>, axum::extract::rejection::QueryRejection>,
) -> Result<Json<Value>, Error> {
    let u = identity(&s, &h).await?;
    let Query(p) = query.map_err(|_| Error::BadRequest)?;
    let (l, o) = p.bounds()?;
    let mut orders = s.repo.sales(u.user_id, l + 1, o).await?;
    let more = orders.len() > l as usize;
    orders.truncate(l as usize);
    let (count, gross, net) = s.repo.revenue(u.user_id).await?;
    Ok(Json(
        json!({"items":orders,"limit":l,"offset":o,"hasMore":more,"paidSales":count,"grossXtr":gross,"sellerAccruedXtr":net,"payoutsAutomated":false}),
    ))
}
async fn webhook(
    State(s): State<AppState>,
    h: HeaderMap,
    ApiJson(update): ApiJson<payments::Update>,
) -> Result<StatusCode, Error> {
    let supplied = h
        .get("x-telegram-bot-api-secret-token")
        .and_then(|v| v.to_str().ok())
        .ok_or(Error::Unauthorized)?;
    if !media::same_secret(&s.config.webhook_secret, supplied) {
        return Err(Error::Unauthorized);
    }
    payments::handle(&s, update).await?;
    Ok(StatusCode::OK)
}
