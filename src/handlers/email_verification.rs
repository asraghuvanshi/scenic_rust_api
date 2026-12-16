//! Email verification by OTP. Both routes need the token from signup or login.
//!
//! Signup already sends the first code; `send-otp` is for "resend code" and
//! for users who log in with an unverified email (`next_step: "verify_email"`).

use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};
use crate::extractors::{AppJson, AuthUser};
use crate::handlers::onboarding::load_account;
use crate::models::onboarding::Progress;
use crate::services::otp;
use crate::state::AppState;

#[derive(Debug, Serialize)]
pub struct SendOtpResponse {
    pub message: String,
    pub expires_in_seconds: i64,
    /// The app can show a countdown and enable "resend" after this.
    pub resend_after_seconds: i64,
}

/// `POST /api/auth/email/send-otp`: sends a new code, replacing the old one.
pub async fn send_otp(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<SendOtpResponse>> {
    let account = {
        let mut conn = state.db.acquire().await?;
        load_account(&mut conn, user.user_id).await?
    };
    if account.email_verified {
        return Err(AppError::Conflict("Your email is already verified".to_string()));
    }

    let sent = otp::send_code(&state, user.user_id, &account.email).await?;
    Ok(Json(SendOtpResponse {
        message: format!("We sent a code to {}", mask_email(&account.email)),
        expires_in_seconds: sent.expires_in_seconds,
        resend_after_seconds: sent.resend_after_seconds,
    }))
}

#[derive(Debug, Deserialize)]
pub struct VerifyOtpRequest {
    pub otp: String,
}

/// `POST /api/auth/email/verify-otp`: returns the updated signup progress.
pub async fn verify_otp(
    State(state): State<AppState>,
    user: AuthUser,
    AppJson(body): AppJson<VerifyOtpRequest>,
) -> AppResult<Json<Progress>> {
    let account = {
        let mut conn = state.db.acquire().await?;
        load_account(&mut conn, user.user_id).await?
    };
    if account.email_verified {
        return Err(AppError::Conflict("Your email is already verified".to_string()));
    }

    otp::verify_code(&state, user.user_id, &body.otp).await?;
    tracing::info!(user_id = %user.user_id, "Email verified");
    Ok(Json(Progress::new(account.purpose, account.completed_step, true)))
}

/// "riya@example.com" -> "r***@example.com"
fn mask_email(email: &str) -> String {
    match email.split_once('@') {
        Some((name, domain)) => {
            let first: String = name.chars().take(1).collect();
            format!("{first}***@{domain}")
        }
        None => "your email".to_string(),
    }
}
