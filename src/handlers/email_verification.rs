use axum::extract::State;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::extractors::{AppJson, AuthUser};
use crate::handlers::onboarding::load_account;
use crate::models::onboarding::Progress;
use crate::response::ApiResponse;
use crate::services::otp::{self, Purpose, Sent};
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct SendOtpResponse {
    pub expires_in_seconds: i64,
    pub resend_after_seconds: i64,
}

impl From<Sent> for SendOtpResponse {
    fn from(sent: Sent) -> Self {
        SendOtpResponse {
            expires_in_seconds: sent.expires_in_seconds,
            resend_after_seconds: sent.resend_after_seconds,
        }
    }
}

pub async fn send_otp(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<ApiResponse<SendOtpResponse>> {
    let account = {
        let mut conn = state.db.acquire().await?;
        load_account(&mut conn, user.user_id).await?
    };
    if account.email_verified {
        return Err(already_verified());
    }

    let sent = otp::send_code(&state, user.user_id, &account.email, Purpose::VerifyEmail).await?;
    Ok(ApiResponse::ok(
        format!("We sent a code to {}", mask_email(&account.email)),
        sent.into(),
    ))
}

#[derive(Debug, Deserialize)]
pub struct VerifyOtpRequest {
    pub otp: String,
}

pub async fn verify_otp(
    State(state): State<AppState>,
    user: AuthUser,
    AppJson(body): AppJson<VerifyOtpRequest>,
) -> AppResult<ApiResponse<Progress>> {
    let account = {
        let mut conn = state.db.acquire().await?;
        load_account(&mut conn, user.user_id).await?
    };
    if account.email_verified {
        return Err(already_verified());
    }

    let mut tx = otp::verify_code(&state, user.user_id, Purpose::VerifyEmail, &body.otp).await?;
    sqlx::query("UPDATE users SET email_verified_at = NOW(), updated_at = NOW() WHERE id = $1")
        .bind(user.user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    tracing::info!(user_id = %user.user_id, "Email verified");
    Ok(ApiResponse::ok("Email verified", Progress::new(account.completed_step, true)))
}

fn already_verified() -> AppError {
    AppError::new(ErrorCode::EmailAlreadyVerified, "Your email is already verified")
}

pub fn mask_email(email: &str) -> String {
    match email.split_once('@') {
        Some((name, domain)) => {
            let first: String = name.chars().take(1).collect();
            format!("{first}***@{domain}")
        }
        None => "your email".to_string(),
    }
}
