use crate::{error::Error, repository::Order};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub user_id: Uuid,
    pub telegram_id: i64,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub status: String,
}
#[async_trait]
pub trait Accounts: Send + Sync {
    async fn verify(&self, token: &str) -> Result<Identity, Error>;
    async fn ready(&self) -> Result<(), Error>;
}
pub struct AccountsHttp {
    pub client: reqwest::Client,
    pub url: String,
    pub key: String,
}
#[async_trait]
impl Accounts for AccountsHttp {
    async fn verify(&self, token: &str) -> Result<Identity, Error> {
        let r = self
            .client
            .post(format!(
                "{}/api/v2/internal/auth/introspect",
                self.url.trim_end_matches('/')
            ))
            .header("x-service-key", &self.key)
            .bearer_auth(token)
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        if r.status() == reqwest::StatusCode::UNAUTHORIZED {
            return Err(Error::Unauthorized);
        }
        if r.status() == reqwest::StatusCode::FORBIDDEN {
            return Err(Error::Forbidden);
        }
        if !r.status().is_success() {
            return Err(Error::Unavailable);
        }
        let id: Identity = r.json().await.map_err(|_| Error::Unavailable)?;
        if id.status != "active" {
            return Err(Error::Forbidden);
        }
        Ok(id)
    }
    async fn ready(&self) -> Result<(), Error> {
        let r = self
            .client
            .get(format!(
                "{}/api/v1/health/ready",
                self.url.trim_end_matches('/')
            ))
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        if !r.status().is_success() {
            return Err(Error::Unavailable);
        }
        Ok(())
    }
}
#[async_trait]
pub trait Telegram: Send + Sync {
    async fn invoice(&self, order: &Order) -> Result<String, Error>;
    async fn answer_precheckout(&self, query: &str, ok: bool) -> Result<(), Error>;
}
pub struct TelegramHttp {
    pub client: reqwest::Client,
    pub token: String,
}
impl TelegramHttp {
    async fn call(
        &self,
        method: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, Error> {
        // Never log reqwest errors: their URL contains the bot credential.
        let r = self
            .client
            .post(format!(
                "https://api.telegram.org/bot{}/{method}",
                self.token
            ))
            .json(&body)
            .send()
            .await
            .map_err(|_| Error::Unavailable)?;
        if !r.status().is_success() {
            return Err(Error::Unavailable);
        }
        let body: serde_json::Value = r.json().await.map_err(|_| Error::Unavailable)?;
        if body.get("ok").and_then(|v| v.as_bool()) != Some(true) {
            return Err(Error::Unavailable);
        }
        body.get("result").cloned().ok_or(Error::Unavailable)
    }
}
#[async_trait]
impl Telegram for TelegramHttp {
    async fn invoice(&self, o: &Order) -> Result<String, Error> {
        let result=self.call("createInvoiceLink",serde_json::json!({"title":o.title.chars().take(32).collect::<String>(),"description":"Доступ к видеокурсу Smart Strength","payload":o.id.to_string(),"provider_token":"","currency":"XTR","prices":[{"label":"Курс","amount":o.amount_xtr}]})).await?;
        result
            .as_str()
            .filter(|s| s.starts_with("https://t.me/"))
            .map(ToOwned::to_owned)
            .ok_or(Error::Unavailable)
    }
    async fn answer_precheckout(&self, query: &str, ok: bool) -> Result<(), Error> {
        let mut body = serde_json::json!({"pre_checkout_query_id":query,"ok":ok});
        if !ok {
            body["error_message"] =
                serde_json::json!("Заказ недоступен. Откройте курс и повторите покупку.");
        }
        self.call("answerPreCheckoutQuery", body).await?;
        Ok(())
    }
}
