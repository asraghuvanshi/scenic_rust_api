//! Blocking and reporting members.

use axum::extract::{Path, Query, State};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::AssertSqlSafe;
use uuid::Uuid;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::extractors::{ActiveUser, AppJson};
use crate::handlers::interests::{PageQuery, lock_members};
use crate::handlers::posts::{decode_cursor, encode_cursor};
use crate::handlers::profile_photos::main_photo_sql;
use crate::models::choices::ReportReason;
use crate::response::ApiResponse;
use crate::state::AppState;
use crate::utils::validate::{MAX_ABOUT_LEN, clean_optional, optional_text};

const DEFAULT_PAGE_SIZE: i64 = 20;
const MAX_PAGE_SIZE: i64 = 50;
const MAX_REPORTS_PER_DAY: i64 = 30;

/// SQL that is true unless the viewer `$1` and `user_id` have blocked each
/// other, in either direction. Every query that shows one member to another
/// needs it. `user_id` is a column name, never user input.
pub fn not_blocked_sql(user_id: &str) -> String {
    format!(
        "NOT EXISTS (SELECT 1 FROM blocks bl
                     WHERE (bl.blocker_id = $1 AND bl.blocked_id = {user_id})
                        OR (bl.blocked_id = $1 AND bl.blocker_id = {user_id}))"
    )
}

// MARK: - Blocking

#[derive(Debug, Deserialize)]
pub struct BlockRequest {
    pub user_id: Uuid,
}

/// POST /api/blocks { user_id }: neither sees the other any more, and any
/// interest between them ends. Blocking twice is fine.
pub async fn block(
    State(state): State<AppState>,
    user: ActiveUser,
    AppJson(body): AppJson<BlockRequest>,
) -> AppResult<ApiResponse<()>> {
    let (me, other) = (user.user_id, body.user_id);
    if me == other {
        return Err(AppError::validation("You cannot block yourself"));
    }

    let mut tx = state.db.begin().await?;
    lock_members(&mut tx, me, other).await?;
    let inserted = sqlx::query(
        "INSERT INTO blocks (blocker_id, blocked_id)
         SELECT $1, user_id FROM profiles WHERE user_id = $2
         ON CONFLICT DO NOTHING",
    )
    .bind(me)
    .bind(other)
    .execute(&mut *tx)
    .await?;
    if inserted.rows_affected() == 0 {
        let already: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM blocks WHERE blocker_id = $1 AND blocked_id = $2)",
        )
        .bind(me)
        .bind(other)
        .fetch_one(&mut *tx)
        .await?;
        if !already {
            return Err(profile_not_found());
        }
    }

    // Closed, not deleted: deleting would let someone who was declined ask
    // again after a block and unblock. Theirs count as declined by me.
    sqlx::query(
        "UPDATE interests
         SET status = CASE WHEN sender_id = $1 THEN 'withdrawn' ELSE 'declined' END,
             closed_at = NOW()
         WHERE ((sender_id = $1 AND receiver_id = $2) OR (sender_id = $2 AND receiver_id = $1))
           AND status IN ('pending', 'accepted')",
    )
    .bind(me)
    .bind(other)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(ApiResponse::ok("Member blocked", ()))
}

/// DELETE /api/blocks/{user_id}. The old connection does not come back.
pub async fn unblock(
    State(state): State<AppState>,
    user: ActiveUser,
    Path(other): Path<Uuid>,
) -> AppResult<ApiResponse<()>> {
    sqlx::query("DELETE FROM blocks WHERE blocker_id = $1 AND blocked_id = $2")
        .bind(user.user_id)
        .bind(other)
        .execute(&state.db)
        .await?;
    Ok(ApiResponse::ok("Member unblocked", ()))
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct BlockedMember {
    pub user_id: Uuid,
    pub full_name: String,
    /// Thumbnail of the main photo; `null` when there is none.
    #[sqlx(skip)]
    pub photo_url: Option<String>,
    #[serde(skip)]
    photo_key: Option<String>,
    pub blocked_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct BlockedPage {
    pub members: Vec<BlockedMember>,
    /// Pass as `cursor` for the next, older page; `null` at the end.
    pub next_cursor: Option<String>,
}

/// GET /api/blocks?cursor=&limit=: members I blocked, latest first. Those who
/// blocked me are never revealed.
pub async fn blocked(
    State(state): State<AppState>,
    user: ActiveUser,
    Query(query): Query<PageQuery>,
) -> AppResult<ApiResponse<BlockedPage>> {
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_SIZE).clamp(1, MAX_PAGE_SIZE);
    let (before_at, before_id) = query.cursor.as_deref().map(decode_cursor).transpose()?.unzip();

    let sql = format!(
        "SELECT p.user_id, p.full_name, {} AS photo_key, b.created_at AS blocked_at
         FROM blocks b JOIN profiles p ON p.user_id = b.blocked_id
         WHERE b.blocker_id = $1
           AND ($2::TIMESTAMPTZ IS NULL OR (b.created_at, b.blocked_id) < ($2, $3))
         ORDER BY b.created_at DESC, b.blocked_id DESC
         LIMIT $4",
        main_photo_sql("p.user_id")
    );
    let mut members: Vec<BlockedMember> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(user.user_id)
        .bind(before_at)
        .bind(before_id)
        .bind(limit + 1)
        .fetch_all(&state.db)
        .await?;

    let has_more = members.len() as i64 > limit;
    members.truncate(limit as usize);
    for member in &mut members {
        member.photo_url = state.storage.url_opt(member.photo_key.as_deref()).await?;
    }
    let next_cursor = members
        .last()
        .filter(|_| has_more)
        .map(|last| encode_cursor(last.blocked_at, last.user_id));
    Ok(ApiResponse::ok("Blocked members", BlockedPage { members, next_cursor }))
}

// MARK: - Reporting

#[derive(Debug, Deserialize)]
pub struct ReportRequest {
    /// Exactly one of these three.
    pub user_id: Option<Uuid>,
    pub post_id: Option<Uuid>,
    pub comment_id: Option<Uuid>,
    pub reason: ReportReason,
    /// Required when the reason is `other`.
    pub details: Option<String>,
}

/// POST /api/reports. The member is not told. Works after a block in either
/// direction, so blocking someone does not protect from being reported.
pub async fn report(
    State(state): State<AppState>,
    user: ActiveUser,
    AppJson(body): AppJson<ReportRequest>,
) -> AppResult<ApiResponse<()>> {
    optional_text("details", &body.details, MAX_ABOUT_LEN)?;
    let details = clean_optional(&body.details);
    if body.reason == ReportReason::Other && details.is_none() {
        return Err(AppError::validation("Please tell us what is wrong"));
    }

    let (target_type, target_id, find) = match (body.user_id, body.post_id, body.comment_id) {
        (Some(id), None, None) => (
            "user",
            id,
            "SELECT p.user_id, m.about_me FROM profiles p
             LEFT JOIN matrimony_details m ON m.user_id = p.user_id WHERE p.user_id = $1",
        ),
        (None, Some(id), None) => ("post", id, "SELECT user_id, body FROM posts WHERE id = $1"),
        (None, None, Some(id)) => {
            ("comment", id, "SELECT user_id, body FROM post_comments WHERE id = $1")
        }
        _ => {
            return Err(AppError::validation("Send exactly one of user_id, post_id or comment_id"));
        }
    };
    let found: Option<(Uuid, Option<String>)> =
        sqlx::query_as(find).bind(target_id).fetch_optional(&state.db).await?;
    let (reported_user_id, text) = found.ok_or_else(|| {
        AppError::new(ErrorCode::NotFound, "What you are reporting is no longer available")
    })?;
    if reported_user_id == user.user_id {
        return Err(AppError::validation("You cannot report yourself"));
    }

    let today: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM reports
         WHERE reporter_id = $1 AND created_at > NOW() - INTERVAL '1 day'",
    )
    .bind(user.user_id)
    .fetch_one(&state.db)
    .await?;
    if today >= MAX_REPORTS_PER_DAY {
        return Err(AppError::rate_limited(
            "You have sent many reports today. Please try again tomorrow",
            24 * 60 * 60,
        ));
    }

    // Reporting the same thing again changes nothing.
    let inserted = sqlx::query(
        "INSERT INTO reports
            (id, reporter_id, reported_user_id, target_type, target_id, reason, details, reported_text)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (reporter_id, target_type, target_id) DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(user.user_id)
    .bind(reported_user_id)
    .bind(target_type)
    .bind(target_id)
    .bind(body.reason.as_str())
    .bind(details)
    .bind(text)
    .execute(&state.db)
    .await?;
    if inserted.rows_affected() == 1 {
        tracing::warn!(%reported_user_id, target_type, reason = body.reason.as_str(), "New report");
    }
    Ok(ApiResponse::ok("Thank you. We will review your report", ()))
}

fn profile_not_found() -> AppError {
    AppError::new(ErrorCode::NotFound, "This profile is not available")
}
