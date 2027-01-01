use chrono::{Duration, Utc};
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::state::AppState;
use crate::utils::jwt;
use crate::utils::token::{hash, random_token};

/// A lost response makes the app retry with the token it already sent; within
/// this window that is treated as a normal refresh instead of theft.
const REUSE_GRACE_SECONDS: i64 = 30;

#[derive(Debug, Serialize)]
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: &'static str,
    pub expires_in_seconds: i64,
}

pub async fn start(state: &AppState, conn: &mut PgConnection, user_id: Uuid) -> AppResult<Tokens> {
    sqlx::query("DELETE FROM refresh_tokens WHERE user_id = $1 AND expires_at < NOW()")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    issue(state, conn, user_id, Uuid::new_v4()).await
}

pub async fn refresh(state: &AppState, refresh_token: &str) -> AppResult<(Uuid, Tokens)> {
    let mut tx = state.db.begin().await?;
    let row: Option<(Uuid, Uuid, Uuid, bool, bool, Option<i64>)> = sqlx::query_as(
        "SELECT id, user_id, family_id,
                expires_at <= NOW(),
                revoked_at IS NOT NULL,
                EXTRACT(EPOCH FROM NOW() - used_at)::BIGINT
         FROM refresh_tokens WHERE token_hash = $1 FOR UPDATE",
    )
    .bind(hash(refresh_token))
    .fetch_optional(&mut *tx)
    .await?;

    let Some((id, user_id, family_id, expired, revoked, used_seconds_ago)) = row else {
        return Err(session_expired());
    };
    if expired || revoked {
        return Err(session_expired());
    }

    match used_seconds_ago {
        Some(seconds) if seconds > REUSE_GRACE_SECONDS => {
            revoke_family(&mut tx, family_id).await?;
            tx.commit().await?;
            tracing::warn!(%user_id, %family_id, "Refresh token reused: session revoked");
            return Err(session_expired());
        }
        Some(_) => {}
        None => {
            sqlx::query("UPDATE refresh_tokens SET used_at = NOW() WHERE id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
    }

    let tokens = issue(state, &mut tx, user_id, family_id).await?;
    tx.commit().await?;
    Ok((user_id, tokens))
}

/// Logs the user out everywhere, e.g. after a password reset.
pub async fn end_all(conn: &mut PgConnection, user_id: Uuid) -> AppResult<()> {
    sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = NOW()
         WHERE user_id = $1 AND revoked_at IS NULL",
    )
    .bind(user_id)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn end(state: &AppState, refresh_token: &str) -> AppResult<()> {
    let mut conn = state.db.acquire().await?;
    let family: Option<(Uuid,)> =
        sqlx::query_as("SELECT family_id FROM refresh_tokens WHERE token_hash = $1")
            .bind(hash(refresh_token))
            .fetch_optional(&mut *conn)
            .await?;
    if let Some((family_id,)) = family {
        revoke_family(&mut conn, family_id).await?;
    }
    Ok(())
}

async fn issue(
    state: &AppState,
    conn: &mut PgConnection,
    user_id: Uuid,
    family_id: Uuid,
) -> AppResult<Tokens> {
    let refresh_token = random_token();
    sqlx::query(
        "INSERT INTO refresh_tokens (id, user_id, family_id, token_hash, expires_at)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(user_id)
    .bind(family_id)
    .bind(hash(&refresh_token))
    .bind(Utc::now() + Duration::days(state.config.refresh_token_days))
    .execute(&mut *conn)
    .await?;

    Ok(Tokens {
        access_token: jwt::create_token(user_id, &state.config)?,
        refresh_token,
        token_type: "Bearer",
        expires_in_seconds: state.config.access_token_minutes * 60,
    })
}

async fn revoke_family(conn: &mut PgConnection, family_id: Uuid) -> AppResult<()> {
    sqlx::query(
        "UPDATE refresh_tokens SET revoked_at = NOW()
         WHERE family_id = $1 AND revoked_at IS NULL",
    )
    .bind(family_id)
    .execute(conn)
    .await?;
    Ok(())
}

fn session_expired() -> AppError {
    AppError::new(ErrorCode::SessionExpired, "Your session has expired, please log in again")
}
