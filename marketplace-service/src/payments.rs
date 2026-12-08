use crate::{error::Error, http::AppState};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct Update {
    pub update_id: i64,
    pub pre_checkout_query: Option<PreCheckout>,
    pub message: Option<Message>,
}
#[derive(Debug, Deserialize)]
pub struct TelegramUser {
    pub id: i64,
}
#[derive(Debug, Deserialize)]
pub struct PreCheckout {
    pub id: String,
    pub from: TelegramUser,
    pub currency: String,
    pub total_amount: i32,
    pub invoice_payload: String,
}
#[derive(Debug, Deserialize)]
pub struct Message {
    pub from: Option<TelegramUser>,
    pub successful_payment: Option<Payment>,
    pub refunded_payment: Option<Payment>,
}
#[derive(Debug, Deserialize)]
pub struct Payment {
    pub currency: String,
    pub total_amount: i32,
    pub invoice_payload: String,
    pub telegram_payment_charge_id: String,
}

pub async fn handle(state: &AppState, update: Update) -> Result<(), Error> {
    if let Some(q) = update.pre_checkout_query {
        let id = Uuid::parse_str(&q.invoice_payload).ok();
        let valid = if let Some(id) = id {
            state
                .repo
                .claim_precheckout(id, q.from.id, q.total_amount, &q.currency, &q.id)
                .await?
        } else {
            false
        };
        state.telegram.answer_precheckout(&q.id, valid).await?;
    }
    if let Some(message) = update.message {
        let actor = message.from.as_ref().map(|u| u.id);
        if let Some(p) = message.successful_payment {
            apply(state, actor, p, false).await?;
        }
        if let Some(p) = message.refunded_payment {
            apply(state, actor, p, true).await?;
        }
    }
    Ok(())
}
async fn apply(
    state: &AppState,
    actor: Option<i64>,
    p: Payment,
    refund: bool,
) -> Result<(), Error> {
    let id = Uuid::parse_str(&p.invoice_payload).map_err(|_| Error::BadRequest)?;
    let order = state.repo.order(id).await?;
    // RefundedPayment may be a service message from the bot; the stored charge/order match is authoritative.
    let telegram = if refund {
        order.telegram_id
    } else {
        actor.ok_or(Error::BadRequest)?
    };
    if refund
        && order
            .charge_id
            .as_deref()
            .is_some_and(|c| c != p.telegram_payment_charge_id)
    {
        return Err(Error::Forbidden);
    }
    state
        .repo
        .apply_payment(
            id,
            telegram,
            p.total_amount,
            &p.currency,
            &p.telegram_payment_charge_id,
            refund,
        )
        .await
}
