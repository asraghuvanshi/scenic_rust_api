//! Interests: one member asks to connect, the other accepts or declines.
//! Two members are connected once an interest between them is accepted.

use axum::extract::{Path, Query, State};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{AssertSqlSafe, PgConnection};
use uuid::Uuid;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::extractors::{ActiveUser, AppJson};
use crate::handlers::posts::{decode_cursor, encode_cursor};
use crate::handlers::profiles::{ProfileCard, card_columns, card_joins};
use crate::handlers::safety::not_blocked_sql;
use crate::response::ApiResponse;
use crate::state::AppState;

const MAX_PER_DAY: i64 = 20;
/// How long after withdrawing the same member can be asked again.
const RESEND_AFTER_DAYS: i64 = 3;
const DEFAULT_PAGE_SIZE: i64 = 20;
const MAX_PAGE_SIZE: i64 = 50;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Interest {
    pub id: Uuid,
    /// `pending`, `accepted`, `declined` or `withdrawn`.
    pub status: String,
    pub sent_by_me: bool,
    pub sent_at: DateTime<Utc>,
    /// When it was accepted, declined or withdrawn.
    pub closed_at: Option<DateTime<Utc>>,
    /// The other member.
    #[sqlx(flatten)]
    pub profile: ProfileCard,
}

#[derive(Debug, Serialize)]
pub struct InterestPage {
    pub interests: Vec<Interest>,
    /// Pass as `cursor` for the next, older page; `null` at the end.
    pub next_cursor: Option<String>,
}

// MARK: - Sending

#[derive(Debug, Deserialize)]
pub struct SendInterest {
    pub user_id: Uuid,
}

/// POST /api/interests { user_id }. If they already asked, this accepts
/// theirs and both are connected.
pub async fn send(
    State(state): State<AppState>,
    user: ActiveUser,
    AppJson(body): AppJson<SendInterest>,
) -> AppResult<ApiResponse<Interest>> {
    let (me, other) = (user.user_id, body.user_id);
    if me == other {
        return Err(AppError::validation("You cannot send an interest to yourself"));
    }

    let mut tx = state.db.begin().await?;
    lock_members(&mut tx, me, other).await?;
    check_receiver(&mut tx, me, other).await?;

    let rows: Vec<(Uuid, Uuid, String, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT id, sender_id, status, closed_at FROM interests
         WHERE (sender_id = $1 AND receiver_id = $2) OR (sender_id = $2 AND receiver_id = $1)
         FOR UPDATE",
    )
    .bind(me)
    .bind(other)
    .fetch_all(&mut *tx)
    .await?;

    if rows.iter().any(|(_, _, status, _)| status == "accepted") {
        return Err(AppError::new(ErrorCode::AlreadyConnected, "You are already connected"));
    }
    if let Some((id, ..)) = rows.iter().find(|(_, from, status, _)| *from == other && status == "pending") {
        sqlx::query("UPDATE interests SET status = 'accepted', closed_at = NOW() WHERE id = $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        let interest = load(&state, me, *id).await?;
        return Ok(ApiResponse::ok("They were interested too. You are now connected", interest));
    }

    let mine = rows.iter().find(|(_, from, ..)| *from == me);
    if let Some((_, _, status, closed_at)) = mine {
        match status.as_str() {
            "pending" => {
                return Err(AppError::new(
                    ErrorCode::InterestExists,
                    "You have already sent an interest to this member",
                ));
            }
            "declined" => {
                return Err(AppError::new(
                    ErrorCode::InterestClosed,
                    "This member declined your interest, so you cannot send another",
                ));
            }
            _ => {
                let allowed_at = closed_at.unwrap_or_default() + Duration::days(RESEND_AFTER_DAYS);
                wait_until(
                    allowed_at,
                    "You withdrew your interest in this member. You can send it again",
                )?;
            }
        }
    }
    check_daily_limit(&mut tx, me).await?;

    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO interests (id, sender_id, receiver_id) VALUES ($1, $2, $3)
         ON CONFLICT (sender_id, receiver_id)
         DO UPDATE SET status = 'pending', sent_at = NOW(), closed_at = NULL
         RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(me)
    .bind(other)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(ApiResponse::created("Interest sent", load(&state, me, id).await?))
}

/// Both members, always in the same order: two people sending to each other at
/// the same moment take turns, so the second one connects them.
pub async fn lock_members(conn: &mut PgConnection, a: Uuid, b: Uuid) -> AppResult<()> {
    sqlx::query("SELECT 1 FROM users WHERE id = ANY($1) ORDER BY id FOR NO KEY UPDATE")
        .bind([a, b])
        .execute(conn)
        .await?;
    Ok(())
}

async fn check_receiver(conn: &mut PgConnection, me: Uuid, other: Uuid) -> AppResult<()> {
    let same_gender: Option<bool> = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT p.gender = (SELECT gender FROM profiles WHERE user_id = $1)
         FROM profiles p JOIN users u ON u.id = p.user_id AND u.status = 'active'
         WHERE p.user_id = $2 AND {}",
        not_blocked_sql("p.user_id")
    )))
    .bind(me)
    .bind(other)
    .fetch_optional(conn)
    .await?;
    match same_gender {
        None => Err(AppError::new(ErrorCode::NotFound, "This profile is not available")),
        // The same rule as suggestions.
        Some(true) => Err(AppError::validation("You cannot send an interest to this member")),
        Some(false) => Ok(()),
    }
}

/// Withdrawn ones count too, or withdrawing would get around the limit.
async fn check_daily_limit(conn: &mut PgConnection, me: Uuid) -> AppResult<()> {
    let (count, oldest): (i64, Option<DateTime<Utc>>) = sqlx::query_as(
        "SELECT COUNT(*), MIN(sent_at) FROM interests
         WHERE sender_id = $1 AND sent_at > NOW() - INTERVAL '1 day'",
    )
    .bind(me)
    .fetch_one(conn)
    .await?;
    if count < MAX_PER_DAY {
        return Ok(());
    }
    wait_until(
        oldest.unwrap_or_else(Utc::now) + Duration::days(1),
        &format!("You can send {MAX_PER_DAY} interests a day. You can send more"),
    )
}

/// An error saying how long to wait, unless `at` has passed.
fn wait_until(at: DateTime<Utc>, message: &str) -> AppResult<()> {
    let seconds = (at - Utc::now()).num_seconds();
    if seconds <= 0 {
        return Ok(());
    }
    let (amount, unit) = match seconds {
        0..3600 => ((seconds + 59) / 60, "minute"),
        3600..86_400 => ((seconds + 3599) / 3600, "hour"),
        _ => ((seconds + 86_399) / 86_400, "day"),
    };
    let plural = if amount == 1 { "" } else { "s" };
    Err(AppError::rate_limited(format!("{message} in {amount} {unit}{plural}"), seconds as u64))
}

// MARK: - Answering and withdrawing

/// POST /api/interests/{id}/accept (receiver only)
pub async fn accept(
    State(state): State<AppState>,
    user: ActiveUser,
    Path(id): Path<Uuid>,
) -> AppResult<ApiResponse<Interest>> {
    close(&state, user.user_id, id, "receiver_id", "accepted").await?;
    let interest = load(&state, user.user_id, id).await?;
    Ok(ApiResponse::ok("Interest accepted. You are now connected", interest))
}

/// POST /api/interests/{id}/decline (receiver only)
pub async fn decline(
    State(state): State<AppState>,
    user: ActiveUser,
    Path(id): Path<Uuid>,
) -> AppResult<ApiResponse<()>> {
    close(&state, user.user_id, id, "receiver_id", "declined").await?;
    Ok(ApiResponse::ok("Interest declined", ()))
}

/// DELETE /api/interests/{id} (sender only, before it is answered)
pub async fn withdraw(
    State(state): State<AppState>,
    user: ActiveUser,
    Path(id): Path<Uuid>,
) -> AppResult<ApiResponse<()>> {
    close(&state, user.user_id, id, "sender_id", "withdrawn").await?;
    Ok(ApiResponse::ok("Interest withdrawn", ()))
}

/// Closes a pending interest. Repeating the same answer is fine: the app may
/// retry after losing the response. `my_column` is one of our constants.
async fn close(
    state: &AppState,
    me: Uuid,
    id: Uuid,
    my_column: &'static str,
    status: &'static str,
) -> AppResult<()> {
    let updated = sqlx::query(AssertSqlSafe(format!(
        "UPDATE interests SET status = $3, closed_at = NOW()
         WHERE id = $1 AND {my_column} = $2 AND status = 'pending'"
    )))
    .bind(id)
    .bind(me)
    .bind(status)
    .execute(&state.db)
    .await?;
    if updated.rows_affected() == 1 {
        return Ok(());
    }

    let current: Option<String> = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT status FROM interests WHERE id = $1 AND {my_column} = $2"
    )))
    .bind(id)
    .bind(me)
    .fetch_optional(&state.db)
    .await?;
    match current.as_deref() {
        None => Err(not_found()),
        Some(current) if current == status => Ok(()),
        Some("withdrawn") => {
            Err(AppError::new(ErrorCode::InterestClosed, "This interest was withdrawn"))
        }
        Some(_) => {
            Err(AppError::new(ErrorCode::InterestClosed, "This interest was already answered"))
        }
    }
}

// MARK: - Lists

#[derive(Debug, Deserialize)]
pub struct PageQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

/// GET /api/interests/received: waiting for my answer, newest first.
pub async fn received(
    State(state): State<AppState>,
    user: ActiveUser,
    Query(query): Query<PageQuery>,
) -> AppResult<ApiResponse<InterestPage>> {
    let filter = "i.receiver_id = $1 AND i.status = 'pending'";
    list(&state, user.user_id, query, filter, "sent_at").await
}

/// GET /api/interests/sent: everything I sent and did not withdraw.
pub async fn sent(
    State(state): State<AppState>,
    user: ActiveUser,
    Query(query): Query<PageQuery>,
) -> AppResult<ApiResponse<InterestPage>> {
    let filter = "i.sender_id = $1 AND i.status <> 'withdrawn'";
    list(&state, user.user_id, query, filter, "sent_at").await
}

/// GET /api/interests/connected: accepted, whoever asked; latest first.
pub async fn connected(
    State(state): State<AppState>,
    user: ActiveUser,
    Query(query): Query<PageQuery>,
) -> AppResult<ApiResponse<InterestPage>> {
    let filter = "(i.sender_id = $1 OR i.receiver_id = $1) AND i.status = 'accepted'";
    list(&state, user.user_id, query, filter, "closed_at").await
}

/// `$1` is the viewer. `p` is the other member's profile.
fn interest_select() -> String {
    format!(
        "WITH me AS (SELECT latitude, longitude FROM profiles WHERE user_id = $1)
         SELECT i.id, i.status, i.sender_id = $1 AS sent_by_me, i.sent_at, i.closed_at, {}
         FROM interests i
         CROSS JOIN me
         JOIN profiles p
           ON p.user_id = CASE WHEN i.sender_id = $1 THEN i.receiver_id ELSE i.sender_id END
         {}",
        card_columns(),
        card_joins()
    )
}

/// `filter` and `time` are our own SQL, never user input.
async fn list(
    state: &AppState,
    me: Uuid,
    query: PageQuery,
    filter: &str,
    time: &str,
) -> AppResult<ApiResponse<InterestPage>> {
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_SIZE).clamp(1, MAX_PAGE_SIZE);
    let (before_at, before_id) = query.cursor.as_deref().map(decode_cursor).transpose()?.unzip();

    let sql = format!(
        "{}
         WHERE {filter} AND ($2::TIMESTAMPTZ IS NULL OR (i.{time}, i.id) < ($2, $3))
         ORDER BY i.{time} DESC, i.id DESC
         LIMIT $4",
        interest_select()
    );
    let mut interests: Vec<Interest> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(me)
        .bind(before_at)
        .bind(before_id)
        .bind(limit + 1)
        .fetch_all(&state.db)
        .await?;

    let has_more = interests.len() as i64 > limit;
    interests.truncate(limit as usize);
    for interest in &mut interests {
        interest.profile.load_photo(state).await?;
    }
    let next_cursor = interests.last().filter(|_| has_more).map(|last| {
        let at = if time == "closed_at" { last.closed_at } else { None };
        encode_cursor(at.unwrap_or(last.sent_at), last.id)
    });
    Ok(ApiResponse::ok("Interests", InterestPage { interests, next_cursor }))
}

async fn load(state: &AppState, me: Uuid, id: Uuid) -> AppResult<Interest> {
    let sql = format!(
        "{} WHERE i.id = $2 AND (i.sender_id = $1 OR i.receiver_id = $1)",
        interest_select()
    );
    let mut interest: Interest = sqlx::query_as(AssertSqlSafe(sql))
        .bind(me)
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(not_found)?;
    interest.profile.load_photo(state).await?;
    Ok(interest)
}

fn not_found() -> AppError {
    AppError::new(ErrorCode::NotFound, "This interest is not available")
}
