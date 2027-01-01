//! Forgot password, in three calls, none of which needs a login:
//! 1. `forgot` emails a code (call it again to resend),
//! 2. `verify_otp` exchanges the code for a short-lived reset token,
//! 3. `reset` sets the new password with that token and logs out every device.

use axum::extract::State;
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::extractors::{AppJson, ClientIp};
use crate::handlers::email_verification::{SendOtpResponse, mask_email};
use crate::models::auth::check_password;
use crate::response::ApiResponse;
use crate::services::otp::{self, Purpose};
use crate::services::session;
use crate::state::AppState;
use crate::utils::{password, token};

const RESET_TOKEN_VALID_MINUTES: i64 = 15;

#[derive(Debug, Deserialize)]
pub struct ForgotPasswordRequest {
    pub email: String,
}

/// Also the resend endpoint. The answer is the same, and as fast, whether or
/// not an account exists, so it cannot be used to find out who is on the app.
pub async fn forgot(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    AppJson(body): AppJson<ForgotPasswordRequest>,
) -> AppResult<ApiResponse<SendOtpResponse>> {
    let email = normalize_email(&body.email)?;

    state.rate_limiter.password_reset(&email, ip)?;

    if let Some(user_id) = find_user(&state, &email).await? {
        // In the background: waiting for the email, or reporting that it
        // failed, would show that the account exists.
        let (state, email) = (state.clone(), email.clone());
        tokio::spawn(async move {
            if let Err(err) = otp::send_code(&state, user_id, &email, Purpose::ResetPassword).await {
                tracing::error!(%user_id, "Password reset code not sent: {err:?}");
            }
        });
    } else {
        tracing::info!("Password reset asked for an email with no account");
    }

    Ok(ApiResponse::ok(
        format!(
            "If an account exists for {}, we sent it a password reset code",
            mask_email(&email)
        ),
        SendOtpResponse {
            expires_in_seconds: otp::CODE_VALID_MINUTES * 60,
            resend_after_seconds: otp::RESEND_COOLDOWN_SECONDS,
        },
    ))
}

#[derive(Debug, Deserialize)]
pub struct VerifyResetOtpRequest {
    pub email: String,
    pub otp: String,
}

#[derive(Debug, Serialize)]
pub struct ResetTokenResponse {
    pub reset_token: String,
    pub expires_in_seconds: i64,
}

pub async fn verify_otp(
    State(state): State<AppState>,
    AppJson(body): AppJson<VerifyResetOtpRequest>,
) -> AppResult<ApiResponse<ResetTokenResponse>> {
    let email = normalize_email(&body.email)?;
    otp::check_format(&body.otp)?;
    // One answer for a wrong, expired or never sent code and for an unknown
    // email: telling them apart would show which accounts exist.
    let wrong = || {
        AppError::new(
            ErrorCode::InvalidOtp,
            "This code is wrong or has expired. Please check it or request a new one",
        )
    };
    let Some(user_id) = find_user(&state, &email).await? else {
        return Err(wrong());
    };

    let mut tx = otp::verify_code(&state, user_id, Purpose::ResetPassword, &body.otp)
        .await
        .map_err(|err| match err.code() {
            ErrorCode::InvalidOtp | ErrorCode::OtpExpired => wrong(),
            _ => err,
        })?;

    let reset_token = token::random_token();
    sqlx::query(
        "INSERT INTO password_resets (user_id, token_hash, expires_at)
         VALUES ($1, $2, $3)
         ON CONFLICT (user_id) DO UPDATE SET
            token_hash = EXCLUDED.token_hash,
            expires_at = EXCLUDED.expires_at,
            created_at = NOW()",
    )
    .bind(user_id)
    .bind(token::hash(&reset_token))
    .bind(Utc::now() + Duration::minutes(RESET_TOKEN_VALID_MINUTES))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(ApiResponse::ok(
        "Code verified. Please choose a new password",
        ResetTokenResponse { reset_token, expires_in_seconds: RESET_TOKEN_VALID_MINUTES * 60 },
    ))
}

#[derive(Debug, Deserialize)]
pub struct ResetPasswordRequest {
    pub reset_token: String,
    pub new_password: String,
}

pub async fn reset(
    State(state): State<AppState>,
    AppJson(body): AppJson<ResetPasswordRequest>,
) -> AppResult<ApiResponse<()>> {
    check_password(&body.new_password)?;
    let token_hash = token::hash(&body.reset_token);

    // Hash before opening the transaction: Argon2 is slow and would hold the row lock.
    let password_hash =
        password::hash_password(body.new_password, &state.hashing_permits).await?;

    let mut tx = state.db.begin().await?;
    let row: Option<(Uuid,)> = sqlx::query_as(
        "DELETE FROM password_resets
         WHERE token_hash = $1 AND expires_at > NOW()
         RETURNING user_id",
    )
    .bind(&token_hash)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((user_id,)) = row else {
        return Err(AppError::new(
            ErrorCode::ResetTokenInvalid,
            "Your password reset has expired. Please request a new code",
        ));
    };

    // The code reached the inbox, which also proves the email is theirs.
    sqlx::query(
        "UPDATE users
         SET password_hash = $2,
             email_verified_at = COALESCE(email_verified_at, NOW()),
             updated_at = NOW()
         WHERE id = $1",
    )
    .bind(user_id)
    .bind(&password_hash)
    .execute(&mut *tx)
    .await?;
    session::end_all(&mut tx, user_id).await?;
    tx.commit().await?;

    tracing::info!(%user_id, "Password reset: all sessions ended");
    Ok(ApiResponse::ok("Password changed. Please log in with your new password", ()))
}

fn normalize_email(email: &str) -> AppResult<String> {
    let email = email.trim().to_lowercase();
    if email.is_empty() || !email.contains('@') {
        return Err(AppError::validation("Please enter a valid email address"));
    }
    Ok(email)
}

async fn find_user(state: &AppState, email: &str) -> AppResult<Option<Uuid>> {
    let row: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_optional(&state.db)
        .await?;
    Ok(row.map(|(id,)| id))
}
