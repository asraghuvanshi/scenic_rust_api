use axum::{
    Json,
    extract::rejection::JsonRejection,
    http::{HeaderValue, StatusCode, header::RETRY_AFTER},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::{Value, json};

use crate::response::Envelope;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidJson,
    ValidationError,
    PayloadTooLarge,
    UnsupportedMediaType,
    TokenMissing,
    TokenInvalid,
    TokenExpired,
    SessionExpired,
    InvalidCredentials,
    AccountNotFound,
    EmailNotVerified,
    ProfileIncomplete,
    NotFound,
    MethodNotAllowed,
    EmailTaken,
    PhoneTaken,
    EmailAlreadyVerified,
    AlreadyConnected,
    InterestExists,
    InterestClosed,
    InvalidOtp,
    OtpExpired,
    ResetTokenInvalid,
    RateLimited,
    RequestTimeout,
    ServiceUnavailable,
    InternalError,
}

impl ErrorCode {
    pub fn status(self) -> StatusCode {
        use ErrorCode::*;
        match self {
            InvalidJson | InvalidOtp | OtpExpired | ResetTokenInvalid => StatusCode::BAD_REQUEST,
            ValidationError => StatusCode::UNPROCESSABLE_ENTITY,
            PayloadTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            UnsupportedMediaType => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            TokenMissing | TokenInvalid | TokenExpired | SessionExpired | InvalidCredentials
            | AccountNotFound => {
                StatusCode::UNAUTHORIZED
            }
            EmailNotVerified | ProfileIncomplete => StatusCode::FORBIDDEN,
            NotFound => StatusCode::NOT_FOUND,
            MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
            EmailTaken | PhoneTaken | EmailAlreadyVerified | AlreadyConnected | InterestExists
            | InterestClosed => StatusCode::CONFLICT,
            RateLimited => StatusCode::TOO_MANY_REQUESTS,
            RequestTimeout => StatusCode::REQUEST_TIMEOUT,
            ServiceUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            InternalError => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

#[derive(Debug)]
pub struct AppError {
    code: ErrorCode,
    message: String,
    data: Option<Value>,
    retry_after_seconds: Option<u64>,
}

pub type AppResult<T> = Result<T, AppError>;

const INTERNAL_MESSAGE: &str = "Something went wrong, please try again";
const UNAVAILABLE_MESSAGE: &str = "Service is temporarily unavailable, please try again";

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        AppError { code, message: message.into(), data: None, retry_after_seconds: None }
    }

    pub fn code(&self) -> ErrorCode {
        self.code
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::ValidationError, message)
    }

    /// The detail is logged, never sent to the client.
    pub fn internal(detail: impl Into<String>) -> Self {
        Self::new(ErrorCode::InternalError, detail)
    }

    pub fn rate_limited(message: impl Into<String>, retry_after_seconds: u64) -> Self {
        let mut err = Self::new(ErrorCode::RateLimited, message)
            .with_data(json!({ "retry_after_seconds": retry_after_seconds }));
        err.retry_after_seconds = Some(retry_after_seconds);
        err
    }

    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.code.status();
        let message = if self.code == ErrorCode::InternalError {
            tracing::error!("Internal error: {}", self.message);
            INTERNAL_MESSAGE.to_string()
        } else {
            self.message
        };

        let body = Envelope {
            success: false,
            status_code: status.as_u16(),
            message,
            error_code: Some(self.code),
            data: self.data,
        };
        let mut response = (status, Json(body)).into_response();
        if let Some(seconds) = self.retry_after_seconds {
            response.headers_mut().insert(RETRY_AFTER, HeaderValue::from(seconds));
        }
        response
    }
}

impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        match err {
            sqlx::Error::PoolTimedOut | sqlx::Error::Io(_) | sqlx::Error::Tls(_) => {
                tracing::error!("Database unavailable: {err}");
                AppError::new(ErrorCode::ServiceUnavailable, UNAVAILABLE_MESSAGE)
            }
            _ => AppError::internal(err.to_string()),
        }
    }
}

impl From<JsonRejection> for AppError {
    fn from(rejection: JsonRejection) -> Self {
        match rejection {
            JsonRejection::JsonDataError(err) => AppError::validation(err.body_text()),
            JsonRejection::MissingJsonContentType(_) => AppError::new(
                ErrorCode::UnsupportedMediaType,
                "Send the body as JSON with Content-Type: application/json",
            ),
            other if other.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                AppError::new(ErrorCode::PayloadTooLarge, "The request body is too large")
            }
            other => AppError::new(ErrorCode::InvalidJson, other.body_text()),
        }
    }
}
