//! Argon2id password hashing. The hash string includes its own random salt
//! and parameters, so it is all that needs storing.

use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use tokio::sync::Semaphore;

use crate::error::AppError;

/// Hashing is tens of milliseconds of CPU, so it runs on the blocking pool
/// (not an async worker) and only while holding a permit (see `AppState`).
pub async fn hash_password(password: String, permits: &Semaphore) -> Result<String, AppError> {
    let _permit = permits
        .acquire()
        .await
        .map_err(|err| AppError::Internal(format!("Hashing limiter closed: {err}")))?;

    let result = tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|hash| hash.to_string())
    })
    .await;

    match result {
        Ok(Ok(hash)) => Ok(hash),
        Ok(Err(err)) => Err(AppError::Internal(format!("Password hashing failed: {err}"))),
        Err(err) => Err(AppError::Internal(format!("Hashing thread failed: {err}"))),
    }
}

/// Costs as much CPU as hashing, so it shares the same limit.
pub async fn verify_password(
    password: String,
    stored_hash: String,
    permits: &Semaphore,
) -> Result<bool, AppError> {
    let _permit = permits
        .acquire()
        .await
        .map_err(|err| AppError::Internal(format!("Hashing limiter closed: {err}")))?;

    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .verify_password(password.as_bytes(), stored_hash.as_str())
            .is_ok()
    })
    .await
    .map_err(|err| AppError::Internal(format!("Hashing thread failed: {err}")))
}
