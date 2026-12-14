//! Password hashing.
//!
//! We never store the password itself. We store a hash: a scrambled value that
//! cannot be turned back into the password. At login we hash what the user
//! typed and compare. If the database ever leaks, the passwords stay safe.
//!
//! Argon2 is the algorithm recommended for passwords today. It is slow on
//! purpose, which makes guessing millions of passwords very expensive.

use argon2::Argon2;
use argon2::password_hash::PasswordHasher;
use tokio::sync::Semaphore;

use crate::error::AppError;

/// Hashes a password and returns the text to store in `users.password_hash`.
///
/// The result looks like `$argon2id$v=19$m=19456,t=2,p=1$<salt>$<hash>`.
/// It includes a random salt, so two users with the same password still get
/// different hashes.
///
/// `permits` limits how many hashes run at once (see `AppState`).
///
/// Why `spawn_blocking`: hashing takes tens of milliseconds of pure CPU work.
/// Running it directly inside an async handler would stop that thread from
/// serving other requests in the meantime. `spawn_blocking` moves the work to
/// a separate thread pool meant for slow, blocking jobs.
pub async fn hash_password(password: String, permits: &Semaphore) -> Result<String, AppError> {
    // Wait for a free permit. The permit is released automatically when
    // `_permit` goes out of scope at the end of this function.
    // `acquire` fails only if the semaphore was closed, which we never do.
    let _permit = permits
        .acquire()
        .await
        .map_err(|err| AppError::Internal(format!("Hashing limiter closed: {err}")))?;

    // `move` gives the closure ownership of `password`, because the closure
    // runs on another thread and may outlive this function call.
    let result = tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|hash| hash.to_string())
    })
    .await;

    // There are two layers of Result:
    // - outer: did the background thread finish? (it fails only on a panic)
    // - inner: did hashing succeed?
    match result {
        Ok(Ok(hash)) => Ok(hash),
        Ok(Err(err)) => Err(AppError::Internal(format!("Password hashing failed: {err}"))),
        Err(err) => Err(AppError::Internal(format!("Hashing thread failed: {err}"))),
    }
}
