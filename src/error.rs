//! Every error response has the same shape, `{ "error": "message" }`, so the
//! app can show `error` to the user without special cases.

use axum::{
    Json,
    extract::rejection::JsonRejection,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

#[derive(Debug)]
pub enum AppError {
    BadRequest(String),
    /// Missing, invalid or expired token, or wrong password.
    Unauthorized(String),
    /// Logged in, but not allowed yet, e.g. email not verified.
    Forbidden(String),
    NotFound(String),
    Conflict(String),
    TooManyRequests(String),
    /// An outside service (like the email provider) failed. The message is
    /// shown to the client; the details are logged where it happened.
    Unavailable(String),
    /// Body errors keep Axum's own status: 422 missing field / unknown choice,
    /// 400 broken JSON, 415 wrong Content-Type, 413 too large.
    Json(JsonRejection),
    /// Logged in full; the client only gets a generic message so internals do not leak.
    Internal(String),
}

pub type AppResult<T> = Result<T, AppError>;

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            AppError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg),
            AppError::Unauthorized(msg) => (StatusCode::UNAUTHORIZED, msg),
            AppError::Forbidden(msg) => (StatusCode::FORBIDDEN, msg),
            AppError::NotFound(msg) => (StatusCode::NOT_FOUND, msg),
            AppError::Conflict(msg) => (StatusCode::CONFLICT, msg),
            AppError::TooManyRequests(msg) => (StatusCode::TOO_MANY_REQUESTS, msg),
            AppError::Unavailable(msg) => (StatusCode::SERVICE_UNAVAILABLE, msg),
            AppError::Json(rejection) => (rejection.status(), rejection.body_text()),
            AppError::Internal(msg) => {
                tracing::error!("Internal error: {msg}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Something went wrong, please try again".to_string(),
                )
            }
        };

        (status, Json(json!({ "error": message }))).into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        AppError::Internal(err.to_string())
    }
}

impl From<JsonRejection> for AppError {
    fn from(rejection: JsonRejection) -> Self {
        AppError::Json(rejection)
    }
}
