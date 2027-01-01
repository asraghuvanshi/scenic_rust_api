use std::net::{IpAddr, SocketAddr};

use axum::{
    extract::{ConnectInfo, FromRequest, FromRequestParts},
    http::{header::AUTHORIZATION, request::Parts},
};
use uuid::Uuid;

use crate::error::{AppError, ErrorCode};
use crate::state::AppState;
use crate::utils::jwt;

#[derive(FromRequest)]
#[from_request(via(axum::Json), rejection(AppError))]
pub struct AppJson<T>(pub T);

/// The caller's address, for rate limits.
pub struct ClientIp(pub IpAddr);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        if state.config.trust_proxy {
            // The last entry is the one our own proxy added; earlier ones come
            // from the caller and can be made up.
            let forwarded = parts
                .headers
                .get_all("x-forwarded-for")
                .iter()
                .next_back()
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.rsplit(',').next())
                .and_then(|ip| ip.trim().parse().ok());
            if let Some(ip) = forwarded {
                return Ok(ClientIp(ip));
            }
            tracing::warn!("TRUST_PROXY is on but X-Forwarded-For is missing or invalid");
        }
        parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ConnectInfo(address)| ClientIp(address.ip()))
            .ok_or_else(|| AppError::internal("The caller's address is not available"))
    }
}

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

/// A logged-in user whose profile is complete (`status = 'active'`).
/// Use it for everything after signup: feed, posts, suggestions.
pub struct ActiveUser {
    pub user_id: Uuid,
}

impl FromRequestParts<AppState> for ActiveUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, AppError> {
        let AuthUser { user_id } = AuthUser::from_request_parts(parts, state).await?;

        let status: Option<String> = sqlx::query_scalar("SELECT status FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_optional(&state.db)
            .await?;
        match status.as_deref() {
            Some("active") => Ok(ActiveUser { user_id }),
            Some(_) => Err(AppError::new(
                ErrorCode::ProfileIncomplete,
                "Please complete your profile first",
            )),
            None => Err(AppError::new(
                ErrorCode::AccountNotFound,
                "Account not found, please sign up again",
            )),
        }
    }
}
