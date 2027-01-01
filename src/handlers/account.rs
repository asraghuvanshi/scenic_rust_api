//! Settings of the signed-in account: change the password, delete the
//! account, write to support. They work before the profile is complete too.

use axum::extract::State;
use serde::Deserialize;
use uuid::Uuid;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::extractors::{AppJson, AuthUser, ClientIp};
use crate::models::auth::check_password;
use crate::response::ApiResponse;
use crate::services::session::{self, Tokens};
use crate::services::storage::SavedPhoto;
use crate::state::AppState;
use crate::utils::password;

const SUPPORT_TOPICS: [&str; 6] = ["account", "profile", "interests", "safety", "bug", "other"];
const MAX_SUPPORT_MESSAGE: usize = 2000;

#[derive(Debug, Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

/// POST /api/account/password: logs out every other device. The answer holds
/// new tokens, because the ones this device had end as well.
pub async fn change_password(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    user: AuthUser,
    AppJson(body): AppJson<ChangePasswordRequest>,
) -> AppResult<ApiResponse<Tokens>> {
    check_password(&body.new_password)?;
    if body.new_password == body.current_password {
        return Err(AppError::validation("Choose a password different from the current one"));
    }
    let old_hash = confirm_password(&state, ip, user.user_id, body.current_password).await?;
    let new_hash = password::hash_password(body.new_password, &state.hashing_permits).await?;

    let mut tx = state.db.begin().await?;
    // The old hash again: a reset finished in the meantime wins.
    let updated = sqlx::query(
        "UPDATE users SET password_hash = $3, updated_at = NOW()
         WHERE id = $1 AND password_hash = $2",
    )
    .bind(user.user_id)
    .bind(&old_hash)
    .bind(&new_hash)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(wrong_password());
    }
    session::end_all(&mut tx, user.user_id).await?;
    let tokens = session::start(&state, &mut tx, user.user_id).await?;
    tx.commit().await?;

    tracing::info!(user_id = %user.user_id, "Password changed: other sessions ended");
    Ok(ApiResponse::ok("Password changed. Other devices were logged out", tokens))
}

#[derive(Debug, Deserialize)]
pub struct DeleteAccountRequest {
    pub password: String,
}

/// POST /api/account/delete: removes the account and everything that belongs
/// to it, at once and for good. Not `DELETE`, because it needs a body.
pub async fn delete_account(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    user: AuthUser,
    AppJson(body): AppJson<DeleteAccountRequest>,
) -> AppResult<ApiResponse<()>> {
    confirm_password(&state, ip, user.user_id, body.password).await?;

    let mut tx = state.db.begin().await?;
    // Locked first, so no photo can be added between listing and deleting.
    sqlx::query("SELECT 1 FROM users WHERE id = $1 FOR UPDATE")
        .bind(user.user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("SELECT 1 FROM posts WHERE user_id = $1 ORDER BY id FOR UPDATE")
        .bind(user.user_id)
        .execute(&mut *tx)
        .await?;
    let photos: Vec<(String, String)> = sqlx::query_as(
        "SELECT storage_key, thumb_key FROM profile_photos WHERE user_id = $1
         UNION ALL
         SELECT ph.storage_key, COALESCE(ph.thumb_key, ph.storage_key)
         FROM post_photos ph JOIN posts p ON p.id = ph.post_id
         WHERE p.user_id = $1",
    )
    .bind(user.user_id)
    .fetch_all(&mut *tx)
    .await?;
    // Every other table follows through ON DELETE CASCADE.
    sqlx::query("DELETE FROM users WHERE id = $1").bind(user.user_id).execute(&mut *tx).await?;
    tx.commit().await?;
    tracing::info!(user_id = %user.user_id, photos = photos.len(), "Account deleted");

    // In the background: with many posts this can outlast the request.
    tokio::spawn(async move {
        for (key, thumb_key) in photos {
            state.storage.delete_photo(&SavedPhoto { key, thumb_key }).await;
        }
    });
    Ok(ApiResponse::ok("Your account has been deleted", ()))
}

#[derive(Debug, Deserialize)]
pub struct SupportRequest {
    pub topic: String,
    pub message: String,
}

/// POST /api/support
pub async fn contact_support(
    State(state): State<AppState>,
    user: AuthUser,
    AppJson(body): AppJson<SupportRequest>,
) -> AppResult<ApiResponse<()>> {
    if !SUPPORT_TOPICS.contains(&body.topic.as_str()) {
        return Err(AppError::validation(format!(
            "topic must be one of: {}",
            SUPPORT_TOPICS.join(", ")
        )));
    }
    let message = body.message.trim();
    if message.is_empty() {
        return Err(AppError::validation("Please write a message"));
    }
    if message.chars().count() > MAX_SUPPORT_MESSAGE {
        return Err(AppError::validation(format!(
            "Your message can have at most {MAX_SUPPORT_MESSAGE} characters"
        )));
    }
    state.rate_limiter.support(user.user_id)?;

    // Selected from users, so a token of a deleted account inserts nothing.
    let inserted = sqlx::query(
        "INSERT INTO support_requests (id, user_id, topic, message)
         SELECT $1, id, $3, $4 FROM users WHERE id = $2",
    )
    .bind(Uuid::new_v4())
    .bind(user.user_id)
    .bind(&body.topic)
    .bind(message)
    .execute(&state.db)
    .await?;
    if inserted.rows_affected() == 0 {
        return Err(account_not_found());
    }
    Ok(ApiResponse::ok("Thank you, we received your message", ()))
}

/// Checks the password of a signed-in user and returns its hash. Wrong tries
/// count as failed logins, so a stolen phone cannot be used to guess it.
async fn confirm_password(
    state: &AppState,
    ip: std::net::IpAddr,
    user_id: Uuid,
    given: String,
) -> AppResult<String> {
    let row: Option<(String, String)> =
        sqlx::query_as("SELECT email, password_hash FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_optional(&state.db)
            .await?;
    let (email, hash) = row.ok_or_else(account_not_found)?;
    let attempt = state.rate_limiter.login(&email, ip)?;
    if !password::verify_password(given, hash.clone(), &state.hashing_permits).await? {
        return Err(wrong_password());
    }
    attempt.succeeded();
    Ok(hash)
}

fn wrong_password() -> AppError {
    AppError::new(ErrorCode::InvalidCredentials, "Your password is incorrect")
}

fn account_not_found() -> AppError {
    AppError::new(ErrorCode::AccountNotFound, "Account not found, please sign up again")
}
