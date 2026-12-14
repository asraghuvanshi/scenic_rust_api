//! One error type for the whole API.
//!
//! Handlers return `AppResult<T>`. When something fails they return an
//! `AppError`, and Axum turns it into an HTTP response with a JSON body like:
//! `{ "error": "Password must be at least 8 characters" }`
//!
//! Every error the API sends uses this same shape, so the app can show
//! `error` to the user without special cases.

use axum::{
    Json,
    extract::rejection::JsonRejection,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

/// Every kind of error the API can send back.
#[derive(Debug)]
pub enum AppError {
    /// 400: the client sent data that breaks a rule. The message explains which.
    BadRequest(String),
    /// 404: the URL or the requested item does not exist.
    NotFound(String),
    /// 409: the request clashes with existing data, e.g. email already registered.
    Conflict(String),
    /// Errors from reading the JSON body (bad JSON, missing field, unknown
    /// choice, wrong content type, body too large). Each carries its own
    /// status code, so we keep the rejection as it is.
    Json(JsonRejection),
    /// 500: something broke on the server. The real message is logged,
    /// but the client only sees a generic text so internals are not leaked.
    Internal(String),
}

/// Shortcut type: `AppResult<T>` is the same as `Result<T, AppError>`.
pub type AppResult<T> = Result<T, AppError>;

/// Tells Axum how to turn an `AppError` into an HTTP response.
/// Because of this, a handler can simply `return Err(AppError::BadRequest(..))`.
impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            AppError::BadRequest(msg) => (StatusCode::BAD_REQUEST, msg),
            AppError::NotFound(msg) => (StatusCode::NOT_FOUND, msg),
            AppError::Conflict(msg) => (StatusCode::CONFLICT, msg),
            // `status()` is the code Axum chose: 422 for a missing field or an
            // unknown choice, 400 for broken JSON, 415 when the
            // Content-Type header is not application/json, 413 when too large.
            // `body_text()` is the explanation, e.g. "missing field `email`".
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

/// Converts database errors into `AppError::Internal`.
/// This is what makes the `?` operator work on sqlx calls inside handlers.
impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        AppError::Internal(err.to_string())
    }
}

/// Converts JSON body errors into `AppError`. Used by the `AppJson` extractor.
impl From<JsonRejection> for AppError {
    fn from(rejection: JsonRejection) -> Self {
        AppError::Json(rejection)
    }
}
