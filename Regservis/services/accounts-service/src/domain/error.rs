use std::collections::BTreeMap;

use thiserror::Error;

#[derive(Debug, Error, Clone)]
pub enum AppError {
    #[error("invalid request: {0}")]
    BadRequest(String),
    #[error("authentication failed")]
    Unauthorized,
    #[error("access denied")]
    Forbidden,
    #[error("resource not found")]
    NotFound,
    #[error("conflict")]
    Conflict,
    #[error("validation failed")]
    Validation(BTreeMap<String, String>),
    #[error("dependency unavailable")]
    Unavailable,
    #[error("internal error")]
    Internal,
}

impl AppError {
    pub fn field(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Validation(BTreeMap::from([(field.into(), message.into())]))
    }
}
