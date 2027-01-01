use chrono::{DateTime, Duration, Utc};
use hmac::{Hmac, KeyInit, Mac};
use rand::RngExt;
use sha2::Sha256;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::state::AppState;

pub const CODE_LEN: usize = 6;
pub const CODE_VALID_MINUTES: i64 = 10;
pub const RESEND_COOLDOWN_SECONDS: i64 = 60;
const MAX_SENDS_PER_HOUR: i16 = 5;
const MAX_ATTEMPTS: i16 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    VerifyEmail,
    ResetPassword,
}

impl Purpose {
    pub fn as_str(self) -> &'static str {
        match self {
            Purpose::VerifyEmail => "verify_email",
            Purpose::ResetPassword => "reset_password",
        }
    }
}

pub struct Sent {
    pub expires_in_seconds: i64,
    pub resend_after_seconds: i64,
}

pub async fn send_code(
    state: &AppState,
    user_id: Uuid,
    email: &str,
    purpose: Purpose,
) -> AppResult<Sent> {
    let now = Utc::now();
    let mut tx = state.db.begin().await?;

    let previous: Option<(DateTime<Utc>, i16, DateTime<Utc>)> = sqlx::query_as(
        "SELECT last_sent_at, send_count, window_started_at
         FROM email_otps WHERE user_id = $1 AND purpose = $2 FOR UPDATE",
    )
    .bind(user_id)
    .bind(purpose.as_str())
    .fetch_optional(&mut *tx)
    .await?;

    let (send_count, window_started_at) = match previous {
        None => (1, now),
        Some((last_sent_at, send_count, window_started_at)) => {
            let wait = RESEND_COOLDOWN_SECONDS - (now - last_sent_at).num_seconds();
            if wait > 0 {
                return Err(AppError::rate_limited(
                    format!("Please wait {wait} seconds before requesting a new code"),
                    wait as u64,
                ));
            }
            if now - window_started_at >= Duration::hours(1) {
                (1, now)
            } else if send_count >= MAX_SENDS_PER_HOUR {
                let wait = 3600 - (now - window_started_at).num_seconds();
                let minutes = (wait + 59) / 60;
                return Err(AppError::rate_limited(
                    format!("Too many codes requested. Please try again in {minutes} minutes"),
                    wait as u64,
                ));
            } else {
                (send_count + 1, window_started_at)
            }
        }
    };

    let code = generate_code();
    sqlx::query(
        "INSERT INTO email_otps
            (user_id, purpose, code_hash, expires_at, attempts, last_sent_at, send_count,
             window_started_at)
         VALUES ($1, $2, $3, $4, 0, $5, $6, $7)
         ON CONFLICT (user_id, purpose) DO UPDATE SET
            code_hash = EXCLUDED.code_hash,
            expires_at = EXCLUDED.expires_at,
            attempts = 0,
            last_sent_at = EXCLUDED.last_sent_at,
            send_count = EXCLUDED.send_count,
            window_started_at = EXCLUDED.window_started_at",
    )
    .bind(user_id)
    .bind(purpose.as_str())
    .bind(hash_code(&state.config.jwt_secret, user_id, purpose, &code))
    .bind(now + Duration::minutes(CODE_VALID_MINUTES))
    .bind(now)
    .bind(send_count)
    .bind(window_started_at)
    .execute(&mut *tx)
    .await?;

    state.mailer.send_otp(email, &code, CODE_VALID_MINUTES, purpose).await?;
    tx.commit().await?;

    Ok(Sent {
        expires_in_seconds: CODE_VALID_MINUTES * 60,
        resend_after_seconds: RESEND_COOLDOWN_SECONDS,
    })
}

/// The trimmed code, if it looks like one.
pub fn check_format(code: &str) -> AppResult<&str> {
    let code = code.trim();
    if code.len() != CODE_LEN || !code.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::validation(format!("The code must be {CODE_LEN} digits")));
    }
    Ok(code)
}

/// Checks the code and uses it up. On success the code is deleted inside the
/// returned transaction: the caller does its own update, then commits.
pub async fn verify_code(
    state: &AppState,
    user_id: Uuid,
    purpose: Purpose,
    code: &str,
) -> AppResult<Transaction<'static, Postgres>> {
    let code = check_format(code)?;

    let mut tx = state.db.begin().await?;
    let row: Option<(Vec<u8>, DateTime<Utc>, i16)> = sqlx::query_as(
        "SELECT code_hash, expires_at, attempts
         FROM email_otps WHERE user_id = $1 AND purpose = $2 FOR UPDATE",
    )
    .bind(user_id)
    .bind(purpose.as_str())
    .fetch_optional(&mut *tx)
    .await?;

    let Some((code_hash, expires_at, attempts)) = row else {
        return Err(AppError::new(
            ErrorCode::OtpExpired,
            "No code has been sent. Please request a new code",
        ));
    };
    if expires_at <= Utc::now() {
        return Err(AppError::new(
            ErrorCode::OtpExpired,
            "This code has expired. Please request a new code",
        ));
    }
    if attempts >= MAX_ATTEMPTS {
        return Err(AppError::new(
            ErrorCode::OtpExpired,
            "Too many wrong attempts. Please request a new code",
        ));
    }

    if !code_matches(&state.config.jwt_secret, user_id, purpose, code, &code_hash) {
        sqlx::query(
            "UPDATE email_otps SET attempts = attempts + 1 WHERE user_id = $1 AND purpose = $2",
        )
        .bind(user_id)
        .bind(purpose.as_str())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;

        let left = MAX_ATTEMPTS - attempts - 1;
        return Err(if left > 0 {
            AppError::new(ErrorCode::InvalidOtp, format!("Incorrect code. {left} attempts left"))
                .with_data(serde_json::json!({ "attempts_left": left }))
        } else {
            AppError::new(ErrorCode::OtpExpired, "Incorrect code. Please request a new code")
        });
    }

    sqlx::query("DELETE FROM email_otps WHERE user_id = $1 AND purpose = $2")
        .bind(user_id)
        .bind(purpose.as_str())
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

fn generate_code() -> String {
    let n: u32 = rand::rng().random_range(0..1_000_000);
    format!("{n:0CODE_LEN$}")
}

fn mac(secret: &str, user_id: Uuid, purpose: Purpose, code: &str) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes())
        .expect("HMAC accepts keys of any length");
    mac.update(b"email-otp:");
    mac.update(purpose.as_str().as_bytes());
    mac.update(b":");
    mac.update(user_id.as_bytes());
    mac.update(code.as_bytes());
    mac
}

fn hash_code(secret: &str, user_id: Uuid, purpose: Purpose, code: &str) -> Vec<u8> {
    mac(secret, user_id, purpose, code).finalize().into_bytes().to_vec()
}

fn code_matches(secret: &str, user_id: Uuid, purpose: Purpose, code: &str, stored: &[u8]) -> bool {
    mac(secret, user_id, purpose, code).verify_slice(stored).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_six_digits() {
        for _ in 0..1000 {
            let code = generate_code();
            assert_eq!(code.len(), CODE_LEN);
            assert!(code.chars().all(|c| c.is_ascii_digit()));
        }
    }

    #[test]
    fn hash_checks_code_and_user() {
        let user = Uuid::new_v4();
        let p = Purpose::VerifyEmail;
        let stored = hash_code("secret", user, p, "123456");
        assert!(code_matches("secret", user, p, "123456", &stored));
        assert!(!code_matches("secret", user, p, "123457", &stored));
        assert!(!code_matches("secret", Uuid::new_v4(), p, "123456", &stored));
        assert!(!code_matches("secret", user, Purpose::ResetPassword, "123456", &stored));
    }
}
