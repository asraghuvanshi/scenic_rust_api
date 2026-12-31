use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;

use crate::error::ErrorCode;

#[derive(Serialize)]
pub struct Envelope<T: Serialize> {
    pub success: bool,
    pub status_code: u16,
    pub message: String,
    pub error_code: Option<ErrorCode>,
    pub data: Option<T>,
}

pub struct ApiResponse<T> {
    status: StatusCode,
    message: String,
    data: T,
}

impl<T: Serialize> ApiResponse<T> {
    pub fn ok(message: impl Into<String>, data: T) -> Self {
        ApiResponse { status: StatusCode::OK, message: message.into(), data }
    }

    pub fn created(message: impl Into<String>, data: T) -> Self {
        ApiResponse { status: StatusCode::CREATED, message: message.into(), data }
    }
}

impl<T: Serialize> IntoResponse for ApiResponse<T> {
    fn into_response(self) -> Response {
        let body = Envelope {
            success: true,
            status_code: self.status.as_u16(),
            message: self.message,
            error_code: None,
            data: Some(self.data),
        };
        (self.status, Json(body)).into_response()
    }
}
