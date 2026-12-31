use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use tokio::sync::Semaphore;

use crate::error::AppError;

pub async fn hash_password(password: String, permits: &Semaphore) -> Result<String, AppError> {
    let _permit = permits
        .acquire()
        .await
        .map_err(|err| AppError::internal(format!("Hashing limiter closed: {err}")))?;

    let result = tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|hash| hash.to_string())
    })
    .await;

    match result {
        Ok(Ok(hash)) => Ok(hash),
        Ok(Err(err)) => Err(AppError::internal(format!("Password hashing failed: {err}"))),
        Err(err) => Err(AppError::internal(format!("Hashing thread failed: {err}"))),
    }
}

pub async fn verify_password(
    password: String,
    stored_hash: String,
    permits: &Semaphore,
) -> Result<bool, AppError> {
    let _permit = permits
        .acquire()
        .await
        .map_err(|err| AppError::internal(format!("Hashing limiter closed: {err}")))?;

    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .verify_password(password.as_bytes(), stored_hash.as_str())
            .is_ok()
    })
    .await
    .map_err(|err| AppError::internal(format!("Hashing thread failed: {err}")))
}
