use crate::error::Error;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CourseInput {
    pub title: String,
    pub description: String,
    pub category: String,
    pub level: String,
    pub price_xtr: i32,
    pub cover_url: Option<String>,
}
impl CourseInput {
    pub fn validate(&self) -> Result<(), Error> {
        bounded("title", &self.title, 1, 120)?;
        bounded("description", &self.description, 1, 6000)?;
        if !["strength", "cardio", "mobility", "recovery"].contains(&self.category.as_str()) {
            return Err(Error::Validation("invalid category".into()));
        }
        if !["beginner", "intermediate", "advanced"].contains(&self.level.as_str()) {
            return Err(Error::Validation("invalid level".into()));
        }
        if !(0..=1_000_000).contains(&self.price_xtr) {
            return Err(Error::Validation("priceXtr must be 0..1000000".into()));
        }
        if let Some(url) = &self.cover_url {
            if !url.starts_with("https://") || url.len() > 2048 {
                return Err(Error::Validation(
                    "coverUrl must be HTTPS, max 2048 bytes".into(),
                ));
            }
        }
        Ok(())
    }
}
pub fn bounded(field: &str, value: &str, min: usize, max: usize) -> Result<(), Error> {
    if value.trim().chars().count() < min || value.chars().count() > max {
        return Err(Error::Validation(format!("{field}: length {min}..{max}")));
    }
    Ok(())
}
pub fn can_watch(
    status: &str,
    price: i32,
    is_preview: bool,
    owner: Uuid,
    viewer: Option<Uuid>,
    purchased: bool,
) -> bool {
    viewer == Some(owner)
        || (purchased && (status == "published" || status == "archived"))
        || (status == "published" && (is_preview || price == 0))
}
pub fn validate_publication(
    price: i32,
    total: i64,
    ready: i64,
    previews: i64,
) -> Result<(), Error> {
    if total == 0 || ready != total {
        return Err(Error::Validation(
            "upload a valid video for every lesson".into(),
        ));
    }
    if price > 0 && (previews == 0 || previews == total) {
        return Err(Error::Validation(
            "paid course requires at least one free preview and one paid lesson".into(),
        ));
    }
    Ok(())
}
pub fn seller_amount(price: i32, fee_bps: i32) -> i32 {
    price - ((i64::from(price) * i64::from(fee_bps)) / 10_000) as i32
}
