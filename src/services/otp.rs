//! Email verification codes (OTP).
//!
//! Stored in PostgreSQL for now (table `email_otps`). Everything that touches
//! that table is in this file, so moving to Redis later only changes here:
//! one key per user with the same fields and a TTL of `CODE_VALID`.
//!
//! Only an HMAC of the code is stored, so a database leak does not expose
//! live codes.

use chrono::{DateTime, Duration, Utc};
use hmac::{Hmac, KeyInit, Mac};
use rand::RngExt;
use sha2::Sha256;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

pub const CODE_LEN: usize = 6;
pub const CODE_VALID_MINUTES: i64 = 10;
/// Wait between two sends to the same user.
pub const RESEND_COOLDOWN_SECONDS: i64 = 60;
/// Sends allowed per user per hour. With `MAX_ATTEMPTS` this caps guessing
/// at 25 tries an hour out of a million possible codes.
const MAX_SENDS_PER_HOUR: i16 = 5;
/// Wrong guesses allowed per code; after that a new code must be requested.
const MAX_ATTEMPTS: i16 = 5;

/// What the app needs to show the "enter code" screen.
pub struct Sent {
    pub expires_in_seconds: i64,
    pub resend_after_seconds: i64,
}

/// Creates a new code (replacing any earlier one) and emails it.
///
/// The row is written in a transaction that commits only after the email is
/// accepted by Resend, so a failed send does not start the resend cooldown.
pub async fn send_code(state: &AppState, user_id: Uuid, email: &str) -> AppResult<Sent> {
    let now = Utc::now();
    let mut tx = state.db.begin().await?;

    // FOR UPDATE: two send requests at once cannot both pass the limits.
    let previous: Option<(DateTime<Utc>, i16, DateTime<Utc>)> = sqlx::query_as(
        "SELECT last_sent_at, send_count, window_started_at
         FROM email_otps WHERE user_id = $1 FOR UPDATE",
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;

    let (send_count, window_started_at) = match previous {
        None => (1, now),
        Some((last_sent_at, send_count, window_started_at)) => {
            let wait = RESEND_COOLDOWN_SECONDS - (now - last_sent_at).num_seconds();
            if wait > 0 {
                return Err(AppError::TooManyRequests(format!(
                    "Please wait {wait} seconds before requesting a new code"
                )));
            }
            if now - window_started_at >= Duration::hours(1) {
                (1, now)
            } else if send_count >= MAX_SENDS_PER_HOUR {
                let minutes = 60 - (now - window_started_at).num_minutes();
                return Err(AppError::TooManyRequests(format!(
                    "Too many codes requested. Please try again in {minutes} minutes"
                )));
            } else {
                (send_count + 1, window_started_at)
            }
        }
    };

    let code = generate_code();
    sqlx::query(
        "INSERT INTO email_otps
            (user_id, code_hash, expires_at, attempts, last_sent_at, send_count, window_started_at)
         VALUES ($1, $2, $3, 0, $4, $5, $6)
         ON CONFLICT (user_id) DO UPDATE SET
            code_hash = EXCLUDED.code_hash,
            expires_at = EXCLUDED.expires_at,
            attempts = 0,
            last_sent_at = EXCLUDED.last_sent_at,
            send_count = EXCLUDED.send_count,
            window_started_at = EXCLUDED.window_started_at",
    )
    .bind(user_id)
    .bind(hash_code(&state.config.jwt_secret, user_id, &code))
    .bind(now + Duration::minutes(CODE_VALID_MINUTES))
    .bind(now)
    .bind(send_count)
    .bind(window_started_at)
    .execute(&mut *tx)
    .await?;

    state.mailer.send_otp(email, &code, CODE_VALID_MINUTES).await?;
    tx.commit().await?;

    Ok(Sent {
        expires_in_seconds: CODE_VALID_MINUTES * 60,
        resend_after_seconds: RESEND_COOLDOWN_SECONDS,
    })
}

/// Checks the code. On success the code is deleted and the email marked verified.
pub async fn verify_code(state: &AppState, user_id: Uuid, code: &str) -> AppResult<()> {
    let code = code.trim();
    if code.len() != CODE_LEN || !code.chars().all(|c| c.is_ascii_digit()) {
        return Err(AppError::BadRequest(format!("The code must be {CODE_LEN} digits")));
    }

    let mut tx = state.db.begin().await?;
    let row: Option<(Vec<u8>, DateTime<Utc>, i16)> = sqlx::query_as(
        "SELECT code_hash, expires_at, attempts FROM email_otps WHERE user_id = $1 FOR UPDATE",
    )
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some((code_hash, expires_at, attempts)) = row else {
        return Err(AppError::BadRequest(
            "No code has been sent. Please request a new code".to_string(),
        ));
    };
    if expires_at <= Utc::now() {
        return Err(AppError::BadRequest(
            "This code has expired. Please request a new code".to_string(),
        ));
    }
    if attempts >= MAX_ATTEMPTS {
        return Err(AppError::TooManyRequests(
            "Too many wrong attempts. Please request a new code".to_string(),
        ));
    }

    if !code_matches(&state.config.jwt_secret, user_id, code, &code_hash) {
        sqlx::query("UPDATE email_otps SET attempts = attempts + 1 WHERE user_id = $1")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;

        let left = MAX_ATTEMPTS - attempts - 1;
        return Err(AppError::BadRequest(if left > 0 {
            format!("Incorrect code. {left} attempts left")
        } else {
            "Incorrect code. Please request a new code".to_string()
        }));
    }

    sqlx::query("DELETE FROM email_otps WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE users SET email_verified_at = NOW(), updated_at = NOW() WHERE id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Uniform 000000-999999 from the OS-seeded, cryptographically secure thread RNG.
fn generate_code() -> String {
    let n: u32 = rand::rng().random_range(0..1_000_000);
    format!("{n:0CODE_LEN$}")
}

/// The user ID is mixed in so the same code for two users gives different hashes.
fn mac(secret: &str, user_id: Uuid, code: &str) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes())
        .expect("HMAC accepts keys of any length");
    mac.update(b"email-otp:");
    mac.update(user_id.as_bytes());
    mac.update(code.as_bytes());
    mac
}

fn hash_code(secret: &str, user_id: Uuid, code: &str) -> Vec<u8> {
    mac(secret, user_id, code).finalize().into_bytes().to_vec()
}

/// Constant-time comparison, so response timing does not leak the code.
fn code_matches(secret: &str, user_id: Uuid, code: &str, stored: &[u8]) -> bool {
    mac(secret, user_id, code).verify_slice(stored).is_ok()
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
        let stored = hash_code("secret", user, "123456");
        assert!(code_matches("secret", user, "123456", &stored));
        assert!(!code_matches("secret", user, "123457", &stored));
        assert!(!code_matches("secret", Uuid::new_v4(), "123456", &stored));
    }
}
