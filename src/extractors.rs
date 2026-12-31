use axum::{
    extract::{FromRequest, FromRequestParts},
    http::{header::AUTHORIZATION, request::Parts},
};
use uuid::Uuid;

use crate::error::{AppError, ErrorCode};
use crate::state::AppState;
use crate::utils::jwt;

#[derive(FromRequest)]
#[from_request(via(axum::Json), rejection(AppError))]
pub struct AppJson<T>(pub T);

pub struct AuthUser {
    pub user_id: Uuid,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let missing = || AppError::new(ErrorCode::TokenMissing, "Please log in first");

        let header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(missing)?;
        let token = header.strip_prefix("Bearer ").ok_or_else(missing)?;

        let user_id = jwt::verify_token(token.trim(), &state.config)?;
        Ok(AuthUser { user_id })
    }
}
