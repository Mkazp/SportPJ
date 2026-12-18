use async_trait::async_trait;
use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    Router,
};
use marketplace_service::{
    config::Config,
    domain::CourseInput,
    error::Error,
    http::{router, AppState},
    ports::{Accounts, Identity, Telegram},
    repository::{Order, Repository},
};
use serde_json::{json, Value};
use sqlx::PgPool;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tower::ServiceExt;
use uuid::Uuid;

struct Identities {
    author: Uuid,
    buyer: Uuid,
    outsider: Uuid,
    unavailable: bool,
}
#[async_trait]
impl Accounts for Identities {
    async fn verify(&self, t: &str) -> Result<Identity, Error> {
        if self.unavailable {
            return Err(Error::Unavailable);
        }
        let (id, telegram_id) = match t {
            "author" => (self.author, 1),
            "buyer" => (self.buyer, 2),
            "outsider" => (self.outsider, 3),
            _ => return Err(Error::Unauthorized),
        };
        Ok(Identity {
            user_id: id,
            telegram_id,
            display_name: t.into(),
            avatar_url: None,
            status: "active".into(),
        })
    }
    async fn ready(&self) -> Result<(), Error> {
        if self.unavailable {
            Err(Error::Unavailable)
        } else {
            Ok(())
        }
    }
}
#[derive(Default)]
struct Bot {
    answers: Mutex<Vec<bool>>,
}
#[async_trait]
impl Telegram for Bot {
    async fn invoice(&self, o: &Order) -> Result<String, Error> {
        Ok(format!("https://t.me/$test-{}", o.id))
    }
    async fn answer_precheckout(&self, _: &str, ok: bool) -> Result<(), Error> {
        self.answers.lock().unwrap().push(ok);
        Ok(())
    }
}
fn config(dir: PathBuf) -> Config {
    Config {
        database_url: "unused".into(),
        accounts_url: "http://accounts.test".into(),
        service_key: "s".repeat(32),
        bot_token: "test-only".into(),
        webhook_secret: "w".repeat(32),
        playback_secret: "p".repeat(32),
        media_dir: dir,
        public_url: "http://localhost:8082".into(),
        host: "127.0.0.1".into(),
        port: 8082,
        max_upload_bytes: 1024,
        fee_bps: 1000,
        origins: vec!["http://localhost:5173".into()],
        ffprobe: "ffprobe".into(),
    }
}
async fn call(
    app: &Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Value,
    extra: Option<(&str, &str)>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json");
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    if let Some((k, v)) = extra {
        builder = builder.header(k, v);
    }
    let r = app
        .clone()
        .oneshot(builder.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = r.status();
    let bytes = to_bytes(r.into_body(), 1_000_000).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[sqlx::test]
#[ignore = "requires isolated PostgreSQL; CI includes ignored tests"]
async fn marketplace_lifecycle_and_payment_security(pool: PgPool) {
    let repo = Repository { pool };
    let temp = tempfile::tempdir().unwrap();
    let author = Uuid::from_u128(1);
    let buyer = Uuid::from_u128(2);
    let outsider = Uuid::from_u128(3);
    let bot = Arc::new(Bot::default());
    let state = AppState {
        repo: repo.clone(),
        accounts: Arc::new(Identities {
            author,
            buyer,
            outsider,
            unavailable: false,
        }),
        telegram: bot.clone(),
        config: Arc::new(config(temp.path().into())),
    };
    let app = router(state).unwrap();
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/marketplace/creator/courses",
            None,
            Value::Null,
            None
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let input = CourseInput {
        title: "Приседания".into(),
        description: "Видеокурс".into(),
        category: "strength".into(),
        level: "beginner".into(),
        price_xtr: 100,
        cover_url: None,
    };
    let c = repo.create(author, &input).await.unwrap();
    assert!(repo.publish(c.id, author).await.is_err());
    assert!(repo.update(c.id, outsider, &input).await.is_err());
    let disposable = repo
        .add_lesson(c.id, author, "Черновой урок", 10, false)
        .await
        .unwrap();
    assert!(repo
        .edit_lesson(disposable.id, outsider, "Чужой", 11, true)
        .await
        .is_err());
    repo.edit_lesson(disposable.id, author, "Исправленный", 11, true)
        .await
        .unwrap();
    assert!(repo
        .delete_lesson(disposable.id, author)
        .await
        .unwrap()
        .is_none());
    assert!(repo
        .catalog(Some("' OR '1'='1"), None, None, None, 20, 0)
        .await
        .unwrap()
        .is_empty());
    let free = repo
        .add_lesson(c.id, author, "Введение", 1, true)
        .await
        .unwrap();
    let paid = repo
        .add_lesson(c.id, author, "Основной урок", 2, false)
        .await
        .unwrap();
    for l in [&free, &paid] {
        let key = Uuid::new_v4();
        tokio::fs::write(
            marketplace_service::media::path(temp.path(), key),
            [0u8; 64],
        )
        .await
        .unwrap();
        repo.save_video(l.id, author, key, 10, 64).await.unwrap();
    }
    repo.publish(c.id, author).await.unwrap();
    assert!(repo.update(c.id, author, &input).await.is_err());
    assert!(repo.delete_lesson(free.id, author).await.is_err());
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/marketplace/lessons/{}/playback", free.id),
            None,
            Value::Null,
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "POST",
            &format!("/api/v1/marketplace/lessons/{}/playback", paid.id),
            None,
            Value::Null,
            None
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let key = Uuid::new_v4().to_string();
    let path = format!("/api/v1/marketplace/courses/{}/checkout", c.id);
    let (status, checkout) = call(
        &app,
        "POST",
        &path,
        Some("buyer"),
        Value::Null,
        Some(("idempotency-key", &key)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let order: Uuid = serde_json::from_value(checkout["order"]["id"].clone()).unwrap();
    let (_, again) = call(
        &app,
        "POST",
        &path,
        Some("buyer"),
        Value::Null,
        Some(("idempotency-key", &key)),
    )
    .await;
    assert_eq!(checkout["order"]["id"], again["order"]["id"]);
    let payload = json!({"update_id":1,"message":{"from":{"id":2},"successful_payment":{"currency":"XTR","total_amount":100,"invoice_payload":order,"telegram_payment_charge_id":"test-charge"}}});
    let webhook = "/api/v1/marketplace/telegram/webhook";
    let secret = "w".repeat(32);
    assert_eq!(
        call(&app, "POST", webhook, None, payload.clone(), None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let mut wrong = payload.clone();
    wrong["message"]["successful_payment"]["total_amount"] = json!(1);
    assert_eq!(
        call(
            &app,
            "POST",
            webhook,
            None,
            wrong,
            Some(("x-telegram-bot-api-secret-token", &secret))
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert!(!repo
        .claim_precheckout(order, 3, 100, "XTR", "bad-actor")
        .await
        .unwrap());
    let (a, b) = tokio::join!(
        repo.claim_precheckout(order, 2, 100, "XTR", "query-a"),
        repo.claim_precheckout(order, 2, 100, "XTR", "query-b")
    );
    assert_ne!(a.unwrap(), b.unwrap());
    for _ in 0..2 {
        assert_eq!(
            call(
                &app,
                "POST",
                webhook,
                None,
                payload.clone(),
                Some(("x-telegram-bot-api-secret-token", &secret))
            )
            .await
            .0,
            StatusCode::OK
        );
    }
    assert_eq!(repo.revenue(author).await.unwrap(), (1, 100, 90));
    assert!(repo.purchased(c.id, buyer).await.unwrap());
    assert!(!repo.purchased(c.id, outsider).await.unwrap());
    let (_, p) = call(
        &app,
        "POST",
        &format!("/api/v1/marketplace/lessons/{}/playback", paid.id),
        Some("buyer"),
        Value::Null,
        None,
    )
    .await;
    let url = reqwest::Url::parse(p["url"].as_str().unwrap()).unwrap();
    let uri = format!("{}?{}", url.path(), url.query().unwrap());
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&uri)
                .header("range", "bytes=0-9")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        to_bytes(response.into_body(), 1024).await.unwrap().len(),
        10
    );
    repo.archive(c.id, author).await.unwrap();
    assert!(repo.purchased(c.id, buyer).await.unwrap());
    let refund = json!({"update_id":2,"message":{"refunded_payment":{"currency":"XTR","total_amount":100,"invoice_payload":order,"telegram_payment_charge_id":"test-charge"}}});
    assert_eq!(
        call(
            &app,
            "POST",
            webhook,
            None,
            refund,
            Some(("x-telegram-bot-api-secret-token", &secret))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(!repo.purchased(c.id, buyer).await.unwrap());
    assert_eq!(repo.revenue(author).await.unwrap(), (0, 0, 0));
    assert_eq!(
        call(&app, "GET", &uri, None, Value::Null, None).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            "POST",
            webhook,
            None,
            payload,
            Some(("x-telegram-bot-api-secret-token", &secret))
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(!repo.purchased(c.id, buyer).await.unwrap());
}

#[sqlx::test]
#[ignore = "requires isolated PostgreSQL; CI includes ignored tests"]
async fn dependency_failure_cors_and_invalid_input(pool: PgPool) {
    let temp = tempfile::tempdir().unwrap();
    let app = router(AppState {
        repo: Repository { pool },
        accounts: Arc::new(Identities {
            author: Uuid::from_u128(1),
            buyer: Uuid::from_u128(2),
            outsider: Uuid::from_u128(3),
            unavailable: true,
        }),
        telegram: Arc::new(Bot::default()),
        config: Arc::new(config(temp.path().into())),
    })
    .unwrap();
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/marketplace/health/ready",
            None,
            Value::Null,
            None
        )
        .await
        .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/marketplace/health/live",
            None,
            Value::Null,
            None
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &app,
            "GET",
            "/api/v1/marketplace/courses?limit=1000",
            None,
            Value::Null,
            None
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let r = app
        .oneshot(
            Request::builder()
                .method("OPTIONS")
                .uri("/api/v1/marketplace/courses")
                .header("origin", "http://localhost:5173")
                .header("access-control-request-method", "GET")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        r.headers()["access-control-allow-origin"],
        "http://localhost:5173"
    );
}
