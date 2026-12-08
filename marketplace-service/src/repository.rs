use crate::{
    domain::{self, CourseInput},
    error::Error,
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Course {
    pub id: Uuid,
    pub author_id: Uuid,
    pub title: String,
    pub description: String,
    pub category: String,
    pub level: String,
    pub price_xtr: i32,
    pub cover_url: Option<String>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}
#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Lesson {
    pub id: Uuid,
    pub course_id: Uuid,
    pub title: String,
    pub position: i32,
    pub is_preview: bool,
    #[serde(skip_serializing)]
    pub video_key: Option<Uuid>,
    pub video_ready: bool,
    pub duration_seconds: Option<i32>,
    pub size_bytes: Option<i64>,
    pub created_at: DateTime<Utc>,
}
#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Order {
    pub id: Uuid,
    pub buyer_id: Uuid,
    #[serde(skip_serializing)]
    pub telegram_id: i64,
    pub course_id: Uuid,
    pub author_id: Uuid,
    pub title: String,
    pub amount_xtr: i32,
    pub seller_amount_xtr: i32,
    pub idempotency_key: Uuid,
    pub invoice_link: Option<String>,
    pub status: String,
    #[serde(skip_serializing)]
    pub charge_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub paid_at: Option<DateTime<Utc>>,
}

#[derive(Clone)]
pub struct Repository {
    pub pool: PgPool,
}
impl Repository {
    pub async fn migrate(&self) -> Result<(), Error> {
        sqlx::migrate!()
            .run(&self.pool)
            .await
            .map_err(|_| Error::Internal)
    }
    pub async fn course(&self, id: Uuid) -> Result<Course, Error> {
        sqlx::query_as("SELECT * FROM courses WHERE id=$1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(Error::NotFound)
    }
    pub async fn lessons(&self, id: Uuid) -> Result<Vec<Lesson>, Error> {
        Ok(sqlx::query_as("SELECT *,video_key IS NOT NULL AS video_ready FROM lessons WHERE course_id=$1 ORDER BY position,id").bind(id).fetch_all(&self.pool).await?)
    }
    pub async fn lesson(&self, id: Uuid) -> Result<Lesson, Error> {
        sqlx::query_as("SELECT *,video_key IS NOT NULL AS video_ready FROM lessons WHERE id=$1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(Error::NotFound)
    }
    pub async fn catalog(
        &self,
        q: Option<&str>,
        category: Option<&str>,
        level: Option<&str>,
        author: Option<Uuid>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<Course>, Error> {
        Ok(sqlx::query_as("SELECT * FROM courses WHERE status='published' AND ($1::text IS NULL OR strpos(lower(title||' '||description),lower($1))>0) AND ($2::text IS NULL OR category=$2) AND ($3::text IS NULL OR level=$3) AND ($4::uuid IS NULL OR author_id=$4) ORDER BY created_at DESC,id LIMIT $5 OFFSET $6").bind(q).bind(category).bind(level).bind(author).bind(limit).bind(offset).fetch_all(&self.pool).await?)
    }
    pub async fn own_courses(
        &self,
        id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<Course>, Error> {
        Ok(sqlx::query_as("SELECT * FROM courses WHERE author_id=$1 ORDER BY created_at DESC,id LIMIT $2 OFFSET $3").bind(id).bind(limit).bind(offset).fetch_all(&self.pool).await?)
    }
    pub async fn library(&self, id: Uuid, limit: i64, offset: i64) -> Result<Vec<Course>, Error> {
        Ok(sqlx::query_as("SELECT c.* FROM courses c WHERE EXISTS (SELECT 1 FROM orders o WHERE o.course_id=c.id AND o.buyer_id=$1 AND o.status='paid') ORDER BY c.created_at DESC,c.id LIMIT $2 OFFSET $3").bind(id).bind(limit).bind(offset).fetch_all(&self.pool).await?)
    }
    pub async fn create(&self, author: Uuid, input: &CourseInput) -> Result<Course, Error> {
        input.validate()?;
        Ok(sqlx::query_as("INSERT INTO courses (author_id,title,description,category,level,price_xtr,cover_url) VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING *").bind(author).bind(input.title.trim()).bind(input.description.trim()).bind(&input.category).bind(&input.level).bind(input.price_xtr).bind(&input.cover_url).fetch_one(&self.pool).await?)
    }
    async fn draft(
        tx: &mut Transaction<'_, Postgres>,
        id: Uuid,
        author: Uuid,
    ) -> Result<Course, Error> {
        let c: Course = sqlx::query_as("SELECT * FROM courses WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut **tx)
            .await?
            .ok_or(Error::NotFound)?;
        if c.author_id != author {
            return Err(Error::Forbidden);
        }
        if c.status != "draft" {
            return Err(Error::Conflict(
                "published/archived content is immutable; create a new course edition".into(),
            ));
        }
        Ok(c)
    }
    pub async fn update(
        &self,
        id: Uuid,
        author: Uuid,
        input: &CourseInput,
    ) -> Result<Course, Error> {
        input.validate()?;
        let mut tx = self.pool.begin().await?;
        Self::draft(&mut tx, id, author).await?;
        let c=sqlx::query_as("UPDATE courses SET title=$2,description=$3,category=$4,level=$5,price_xtr=$6,cover_url=$7,updated_at=now() WHERE id=$1 RETURNING *").bind(id).bind(input.title.trim()).bind(input.description.trim()).bind(&input.category).bind(&input.level).bind(input.price_xtr).bind(&input.cover_url).fetch_one(&mut *tx).await?;
        tx.commit().await?;
        Ok(c)
    }
    pub async fn add_lesson(
        &self,
        id: Uuid,
        author: Uuid,
        title: &str,
        position: i32,
        is_preview: bool,
    ) -> Result<Lesson, Error> {
        domain::bounded("title", title, 1, 160)?;
        if !(1..=1000).contains(&position) {
            return Err(Error::Validation("position must be 1..1000".into()));
        }
        let mut tx = self.pool.begin().await?;
        Self::draft(&mut tx, id, author).await?;
        let l=sqlx::query_as("INSERT INTO lessons (course_id,title,position,is_preview) VALUES ($1,$2,$3,$4) RETURNING *,video_key IS NOT NULL AS video_ready").bind(id).bind(title.trim()).bind(position).bind(is_preview).fetch_one(&mut *tx).await?;
        tx.commit().await?;
        Ok(l)
    }
    pub async fn save_video(
        &self,
        lesson: Uuid,
        author: Uuid,
        key: Uuid,
        duration: i32,
        size: i64,
    ) -> Result<Lesson, Error> {
        let l = self.lesson(lesson).await?;
        let mut tx = self.pool.begin().await?;
        Self::draft(&mut tx, l.course_id, author).await?;
        let result=sqlx::query_as("UPDATE lessons SET video_key=$2,duration_seconds=$3,size_bytes=$4 WHERE id=$1 AND video_key IS NULL RETURNING *,video_key IS NOT NULL AS video_ready").bind(lesson).bind(key).bind(duration).bind(size).fetch_optional(&mut *tx).await?.ok_or_else(||Error::Conflict("video already uploaded".into()))?;
        tx.commit().await?;
        Ok(result)
    }
    pub async fn edit_lesson(
        &self,
        id: Uuid,
        author: Uuid,
        title: &str,
        position: i32,
        is_preview: bool,
    ) -> Result<Lesson, Error> {
        domain::bounded("title", title, 1, 160)?;
        if !(1..=1000).contains(&position) {
            return Err(Error::Validation("position must be 1..1000".into()));
        }
        let l = self.lesson(id).await?;
        let mut tx = self.pool.begin().await?;
        Self::draft(&mut tx, l.course_id, author).await?;
        let result=sqlx::query_as("UPDATE lessons SET title=$2,position=$3,is_preview=$4 WHERE id=$1 RETURNING *,video_key IS NOT NULL AS video_ready").bind(id).bind(title.trim()).bind(position).bind(is_preview).fetch_one(&mut *tx).await?;
        tx.commit().await?;
        Ok(result)
    }
    pub async fn delete_lesson(&self, id: Uuid, author: Uuid) -> Result<Option<Uuid>, Error> {
        let l = self.lesson(id).await?;
        let mut tx = self.pool.begin().await?;
        Self::draft(&mut tx, l.course_id, author).await?;
        let key: Option<Uuid> =
            sqlx::query_scalar("DELETE FROM lessons WHERE id=$1 RETURNING video_key")
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
        tx.commit().await?;
        Ok(key)
    }
    pub async fn publish(&self, id: Uuid, author: Uuid) -> Result<Course, Error> {
        let mut tx = self.pool.begin().await?;
        let c = Self::draft(&mut tx, id, author).await?;
        let(total,ready,previews):(i64,i64,i64)=sqlx::query_as("SELECT count(*),count(video_key),count(*) FILTER(WHERE is_preview) FROM lessons WHERE course_id=$1").bind(id).fetch_one(&mut *tx).await?;
        domain::validate_publication(c.price_xtr, total, ready, previews)?;
        let c = sqlx::query_as(
            "UPDATE courses SET status='published',updated_at=now() WHERE id=$1 RETURNING *",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(c)
    }
    pub async fn archive(&self, id: Uuid, author: Uuid) -> Result<Course, Error> {
        sqlx::query_as("UPDATE courses SET status='archived',updated_at=now() WHERE id=$1 AND author_id=$2 AND status IN ('published','archived') RETURNING *").bind(id).bind(author).fetch_optional(&self.pool).await?.ok_or(Error::Forbidden)
    }
    pub async fn purchased(&self, course: Uuid, buyer: Uuid) -> Result<bool, Error> {
        Ok(sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM orders WHERE course_id=$1 AND buyer_id=$2 AND status='paid')").bind(course).bind(buyer).fetch_one(&self.pool).await?)
    }
    pub async fn order(&self, id: Uuid) -> Result<Order, Error> {
        sqlx::query_as("SELECT * FROM orders WHERE id=$1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(Error::NotFound)
    }
    pub async fn claim_precheckout(
        &self,
        id: Uuid,
        telegram: i64,
        amount: i32,
        currency: &str,
        query: &str,
    ) -> Result<bool, Error> {
        if currency != "XTR" {
            return Ok(false);
        }
        let result=sqlx::query("UPDATE orders o SET checkout_query_id=$4 WHERE o.id=$1 AND o.telegram_id=$2 AND o.amount_xtr=$3 AND o.status='pending' AND o.expires_at>now() AND (o.checkout_query_id IS NULL OR o.checkout_query_id=$4) AND EXISTS(SELECT 1 FROM courses c WHERE c.id=o.course_id AND c.status='published')")
            .bind(id).bind(telegram).bind(amount).bind(query).execute(&self.pool).await?;
        Ok(result.rows_affected() == 1)
    }
    pub async fn new_order(
        &self,
        course: Uuid,
        buyer: Uuid,
        telegram: i64,
        key: Uuid,
        fee: i32,
    ) -> Result<Order, Error> {
        let mut tx = self.pool.begin().await?;
        let c: Course = sqlx::query_as("SELECT * FROM courses WHERE id=$1 FOR UPDATE")
            .bind(course)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Error::NotFound)?;
        let old: Option<Order> =
            sqlx::query_as("SELECT * FROM orders WHERE buyer_id=$1 AND idempotency_key=$2")
                .bind(buyer)
                .bind(key)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some(old) = old {
            if old.course_id != course {
                return Err(Error::Conflict(
                    "idempotency key belongs to another course".into(),
                ));
            }
            return Ok(old);
        }
        if c.status != "published" || c.price_xtr == 0 || c.author_id == buyer {
            return Err(Error::Conflict("course cannot be purchased".into()));
        }
        let old:Option<Order>=sqlx::query_as("SELECT * FROM orders WHERE buyer_id=$1 AND course_id=$2 AND status IN ('pending','paid') FOR UPDATE").bind(buyer).bind(course).fetch_optional(&mut *tx).await?;
        if let Some(old) = old {
            if old.status == "paid" {
                return Err(Error::Conflict("already purchased".into()));
            }
            if old.expires_at > Utc::now() {
                return Ok(old);
            }
            // Preserve the invoice payload even after expiry: a delayed legitimate success must still be honoured.
            return Err(Error::Conflict(
                "previous checkout expired; contact support to reconcile before retry".into(),
            ));
        }
        let order=sqlx::query_as("INSERT INTO orders (buyer_id,telegram_id,course_id,author_id,title,amount_xtr,seller_amount_xtr,idempotency_key) VALUES($1,$2,$3,$4,$5,$6,$7,$8) RETURNING *").bind(buyer).bind(telegram).bind(course).bind(c.author_id).bind(&c.title).bind(c.price_xtr).bind(domain::seller_amount(c.price_xtr,fee)).bind(key).fetch_one(&mut *tx).await?;
        tx.commit().await?;
        Ok(order)
    }
    pub async fn invoice(&self, id: Uuid, url: &str) -> Result<Order, Error> {
        Ok(sqlx::query_as(
            "UPDATE orders SET invoice_link=COALESCE(invoice_link,$2) WHERE id=$1 RETURNING *",
        )
        .bind(id)
        .bind(url)
        .fetch_one(&self.pool)
        .await?)
    }
    pub async fn sales(&self, author: Uuid, limit: i64, offset: i64) -> Result<Vec<Order>, Error> {
        Ok(sqlx::query_as("SELECT * FROM orders WHERE author_id=$1 AND status IN ('paid','refunded') ORDER BY paid_at DESC,id LIMIT $2 OFFSET $3").bind(author).bind(limit).bind(offset).fetch_all(&self.pool).await?)
    }
    pub async fn revenue(&self, author: Uuid) -> Result<(i64, i64, i64), Error> {
        Ok(sqlx::query_as("SELECT count(*) FILTER(WHERE status='paid'),COALESCE(sum(amount_xtr) FILTER(WHERE status='paid'),0)::bigint,COALESCE(sum(seller_amount_xtr) FILTER(WHERE status='paid'),0)::bigint FROM orders WHERE author_id=$1").bind(author).fetch_one(&self.pool).await?)
    }
    pub async fn apply_payment(
        &self,
        id: Uuid,
        telegram: i64,
        amount: i32,
        currency: &str,
        charge: &str,
        refund: bool,
    ) -> Result<(), Error> {
        if currency != "XTR" || charge.is_empty() || charge.len() > 512 {
            return Err(Error::BadRequest);
        }
        let mut tx = self.pool.begin().await?;
        let o: Order = sqlx::query_as("SELECT * FROM orders WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(Error::NotFound)?;
        if o.telegram_id != telegram || o.amount_xtr != amount {
            return Err(Error::Forbidden);
        }
        if let Some(old) = &o.charge_id {
            if old != charge {
                return Err(Error::Conflict("different charge for order".into()));
            }
        }
        if o.status == "refunded" {
            tx.commit().await?;
            return Ok(());
        }
        let status = if refund { "refunded" } else { "paid" };
        sqlx::query(
            "UPDATE orders SET status=$2,charge_id=$3,paid_at=COALESCE(paid_at,now()) WHERE id=$1",
        )
        .bind(id)
        .bind(status)
        .bind(charge)
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO payment_events (charge_id,order_id,kind) VALUES($1,$2,$3) ON CONFLICT(charge_id) DO UPDATE SET kind=CASE WHEN payment_events.kind='refunded' THEN 'refunded' ELSE EXCLUDED.kind END,updated_at=now() WHERE payment_events.order_id=EXCLUDED.order_id").bind(charge).bind(id).bind(status).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }
}
