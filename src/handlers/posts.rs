//! The home feed: posts with up to 4 photos, likes and comments.

use std::collections::HashMap;

use axum::extract::{Multipart, Path, Query, State};
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use sqlx::AssertSqlSafe;
use uuid::Uuid;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::extractors::{ActiveUser, AppJson};
use crate::handlers::profile_photos::{MAX_PHOTO_BYTES, bad_upload, main_photo_sql, read_photo};
use crate::handlers::safety::not_blocked_sql;
use crate::response::ApiResponse;
use crate::services::images;
use crate::services::storage::{Folder, SavedPhoto};
use crate::state::AppState;

pub const MAX_PHOTOS: usize = 4;
/// Whole multipart body: the photos plus room for the text.
pub const MAX_UPLOAD_BYTES: usize = MAX_PHOTOS * MAX_PHOTO_BYTES + 64 * 1024;
const MAX_POST_LEN: usize = 2000;
const MAX_COMMENT_LEN: usize = 500;
const DEFAULT_PAGE_SIZE: i64 = 20;
const MAX_PAGE_SIZE: i64 = 50;

// MARK: - Response shapes

#[derive(Debug, Serialize)]
pub struct Author {
    pub user_id: Uuid,
    pub full_name: String,
    pub age: i32,
    pub city: Option<String>,
    pub profession: Option<String>,
    /// Thumbnail of the main profile photo.
    pub photo_url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Photo {
    /// A full URL, or a path such as `/uploads/posts/<id>.jpg` to append to
    /// the API base URL.
    pub url: String,
    /// At most 400 px. Same as `url` for older photos.
    pub thumb_url: String,
}

#[derive(Debug, Serialize)]
pub struct Post {
    pub id: Uuid,
    pub author: Author,
    pub body: Option<String>,
    pub photos: Vec<Photo>,
    pub like_count: i64,
    pub comment_count: i64,
    pub liked_by_me: bool,
    pub is_mine: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct PostPage {
    pub posts: Vec<Post>,
    /// Pass as `cursor` for the next, older page; `null` at the end.
    pub next_cursor: Option<String>,
}

#[derive(sqlx::FromRow)]
struct PostRow {
    id: Uuid,
    user_id: Uuid,
    body: Option<String>,
    created_at: DateTime<Utc>,
    full_name: String,
    age: i32,
    city: Option<String>,
    profession: Option<String>,
    photo_key: Option<String>,
    like_count: i64,
    comment_count: i64,
    liked_by_me: bool,
}

// Built into queries with format! (hence AssertSqlSafe): only constants are
// spliced in; every user value is a bound parameter.
fn post_select() -> String {
    format!(
        "
    SELECT p.id, p.user_id, p.body, p.created_at,
           pr.full_name, EXTRACT(YEAR FROM AGE(pr.date_of_birth))::INT AS age, pr.city,
           COALESCE(pf.name, pr.profession_other) AS profession,
           {main_photo} AS photo_key,
           (SELECT COUNT(*) FROM post_likes l WHERE l.post_id = p.id) AS like_count,
           (SELECT COUNT(*) FROM post_comments c
            WHERE c.post_id = p.id AND {comment_visible}) AS comment_count,
           EXISTS (SELECT 1 FROM post_likes l WHERE l.post_id = p.id AND l.user_id = $1) AS liked_by_me
    FROM posts p
    JOIN users u ON u.id = p.user_id AND u.status = 'active' AND {not_blocked}
    JOIN profiles pr ON pr.user_id = p.user_id
    LEFT JOIN professions pf ON pf.id = pr.profession_id",
        main_photo = main_photo_sql("p.user_id"),
        not_blocked = not_blocked_sql("p.user_id"),
        comment_visible = not_blocked_sql("c.user_id"),
    )
}

// MARK: - Feed

#[derive(Debug, Deserialize)]
pub struct FeedQuery {
    /// Only this member's posts (their profile page).
    pub author_id: Option<Uuid>,
    /// Search text, matched in the post or its author's name, city or profession.
    pub q: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

/// GET /api/posts?author_id=&cursor=&limit=20: everyone's posts, newest first.
pub async fn feed(
    State(state): State<AppState>,
    user: ActiveUser,
    Query(query): Query<FeedQuery>,
) -> AppResult<ApiResponse<PostPage>> {
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_SIZE).clamp(1, MAX_PAGE_SIZE);
    let (before_at, before_id) = match query.cursor.as_deref() {
        Some(cursor) => {
            let (at, id) = decode_cursor(cursor)?;
            (Some(at), Some(id))
        }
        None => (None, None),
    };

    let sql = format!(
        "{}
         WHERE ($2::UUID IS NULL OR p.user_id = $2)
           AND ($3::TIMESTAMPTZ IS NULL OR (p.created_at, p.id) < ($3, $4))
           AND ($6::TEXT IS NULL OR p.body ILIKE $6 OR pr.full_name ILIKE $6
                OR pr.city ILIKE $6 OR COALESCE(pf.name, pr.profession_other) ILIKE $6)
         ORDER BY p.created_at DESC, p.id DESC
         LIMIT $5",
        post_select()
    );
    let mut rows: Vec<PostRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(user.user_id)
        .bind(query.author_id)
        .bind(before_at)
        .bind(before_id)
        .bind(limit + 1)
        .bind(search_pattern(query.q.as_deref()))
        .fetch_all(&state.db)
        .await?;

    let has_more = rows.len() as i64 > limit;
    rows.truncate(limit as usize);
    let next_cursor = if has_more {
        rows.last().map(|row| encode_cursor(row.created_at, row.id))
    } else {
        None
    };

    let posts = with_photos(&state, user.user_id, rows).await?;
    Ok(ApiResponse::ok("Posts", PostPage { posts, next_cursor }))
}

/// GET /api/posts/{post_id}
pub async fn get_post(
    State(state): State<AppState>,
    user: ActiveUser,
    Path(post_id): Path<Uuid>,
) -> AppResult<ApiResponse<Post>> {
    let post = load_post(&state, user.user_id, post_id).await?;
    Ok(ApiResponse::ok("Post", post))
}

// MARK: - Creating and deleting

/// POST /api/posts, multipart/form-data: an optional `body` text part and
/// up to 4 `photos` file parts (JPEG, PNG or WebP, 8 MB each).
pub async fn create_post(
    State(state): State<AppState>,
    user: ActiveUser,
    mut multipart: Multipart,
) -> AppResult<ApiResponse<Post>> {
    let mut body: Option<String> = None;
    let mut photos: Vec<Vec<u8>> = Vec::new();

    while let Some(field) = multipart.next_field().await.map_err(bad_upload)? {
        match field.name() {
            Some("body") => {
                let text = field.text().await.map_err(bad_upload)?;
                let text = text.trim();
                if text.chars().count() > MAX_POST_LEN {
                    return Err(AppError::validation(format!(
                        "A post can be at most {MAX_POST_LEN} characters"
                    )));
                }
                body = (!text.is_empty()).then(|| text.to_string());
            }
            Some("photos") => {
                if photos.len() == MAX_PHOTOS {
                    return Err(AppError::validation(format!("Add at most {MAX_PHOTOS} photos")));
                }
                photos.push(read_photo(field).await?);
            }
            _ => {}
        }
    }

    if body.is_none() && photos.is_empty() {
        return Err(AppError::validation("Write something or add a photo"));
    }

    // Files first, so a failed write leaves no half-made post behind.
    let mut saved_photos: Vec<SavedPhoto> = Vec::with_capacity(photos.len());
    for bytes in photos {
        let saved = match images::process(bytes, &state.image_permits).await {
            Ok(photo) => state.storage.save_photo(Folder::Posts, photo).await,
            Err(err) => Err(err),
        };
        match saved {
            Ok(photo) => saved_photos.push(photo),
            Err(err) => {
                remove_files(&state, &saved_photos).await;
                return Err(err);
            }
        }
    }

    let post_id = Uuid::new_v4();
    let saved: AppResult<()> = async {
        let mut tx = state.db.begin().await?;
        sqlx::query("INSERT INTO posts (id, user_id, body) VALUES ($1, $2, $3)")
            .bind(post_id)
            .bind(user.user_id)
            .bind(&body)
            .execute(&mut *tx)
            .await?;
        for (position, photo) in saved_photos.iter().enumerate() {
            sqlx::query(
                "INSERT INTO post_photos (id, post_id, storage_key, thumb_key, position)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(Uuid::new_v4())
            .bind(post_id)
            .bind(&photo.key)
            .bind(&photo.thumb_key)
            .bind(position as i16)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }
    .await;

    if let Err(err) = saved {
        remove_files(&state, &saved_photos).await;
        return Err(err);
    }

    let post = load_post(&state, user.user_id, post_id).await?;
    Ok(ApiResponse::created("Posted", post))
}

/// DELETE /api/posts/{post_id}: only the author can.
pub async fn delete_post(
    State(state): State<AppState>,
    user: ActiveUser,
    Path(post_id): Path<Uuid>,
) -> AppResult<ApiResponse<()>> {
    let mut tx = state.db.begin().await?;
    let photos: Vec<(String, Option<String>)> =
        sqlx::query_as("SELECT storage_key, thumb_key FROM post_photos WHERE post_id = $1")
            .bind(post_id)
            .fetch_all(&mut *tx)
            .await?;
    let deleted = sqlx::query("DELETE FROM posts WHERE id = $1 AND user_id = $2")
        .bind(post_id)
        .bind(user.user_id)
        .execute(&mut *tx)
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(post_not_found());
    }
    tx.commit().await?;

    let photos: Vec<SavedPhoto> = photos
        .into_iter()
        .map(|(key, thumb)| SavedPhoto { thumb_key: thumb.unwrap_or_else(|| key.clone()), key })
        .collect();
    remove_files(&state, &photos).await;
    Ok(ApiResponse::ok("Post deleted", ()))
}

// MARK: - Likes

#[derive(Debug, Serialize)]
pub struct LikeState {
    pub liked_by_me: bool,
    pub like_count: i64,
}

/// PUT /api/posts/{post_id}/like (liking twice is fine).
pub async fn like(
    State(state): State<AppState>,
    user: ActiveUser,
    Path(post_id): Path<Uuid>,
) -> AppResult<ApiResponse<LikeState>> {
    ensure_post_exists(&state, user.user_id, post_id).await?;
    sqlx::query(
        "INSERT INTO post_likes (post_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(post_id)
    .bind(user.user_id)
    .execute(&state.db)
    .await?;
    like_state(&state, user.user_id, post_id).await
}

/// DELETE /api/posts/{post_id}/like
pub async fn unlike(
    State(state): State<AppState>,
    user: ActiveUser,
    Path(post_id): Path<Uuid>,
) -> AppResult<ApiResponse<LikeState>> {
    ensure_post_exists(&state, user.user_id, post_id).await?;
    sqlx::query("DELETE FROM post_likes WHERE post_id = $1 AND user_id = $2")
        .bind(post_id)
        .bind(user.user_id)
        .execute(&state.db)
        .await?;
    like_state(&state, user.user_id, post_id).await
}

async fn like_state(state: &AppState, user_id: Uuid, post_id: Uuid) -> AppResult<ApiResponse<LikeState>> {
    let (liked_by_me, like_count): (bool, i64) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM post_likes WHERE post_id = $1 AND user_id = $2),
                (SELECT COUNT(*) FROM post_likes WHERE post_id = $1)",
    )
    .bind(post_id)
    .bind(user_id)
    .fetch_one(&state.db)
    .await?;
    Ok(ApiResponse::ok("OK", LikeState { liked_by_me, like_count }))
}

// MARK: - Comments

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Comment {
    pub id: Uuid,
    pub user_id: Uuid,
    pub full_name: String,
    /// Thumbnail of the author's main profile photo.
    #[sqlx(skip)]
    pub photo_url: Option<String>,
    #[serde(skip)]
    photo_key: Option<String>,
    pub body: String,
    pub is_mine: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct CommentPage {
    pub comments: Vec<Comment>,
    /// Pass as `cursor` for the next, newer page; `null` at the end.
    pub next_cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CommentQuery {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

fn comment_select() -> String {
    format!(
        "
    SELECT c.id, c.user_id, pr.full_name, {main_photo} AS photo_key, c.body, c.user_id = $1 AS is_mine, c.created_at
    FROM post_comments c
    JOIN users u ON u.id = c.user_id AND u.status = 'active' AND {not_blocked}
    JOIN profiles pr ON pr.user_id = c.user_id",
        main_photo = main_photo_sql("c.user_id"),
        not_blocked = not_blocked_sql("c.user_id"),
    )
}

/// GET /api/posts/{post_id}/comments?cursor=&limit=: oldest first.
pub async fn comments(
    State(state): State<AppState>,
    user: ActiveUser,
    Path(post_id): Path<Uuid>,
    Query(query): Query<CommentQuery>,
) -> AppResult<ApiResponse<CommentPage>> {
    ensure_post_exists(&state, user.user_id, post_id).await?;
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_SIZE).clamp(1, MAX_PAGE_SIZE);
    let (after_at, after_id) = match query.cursor.as_deref() {
        Some(cursor) => {
            let (at, id) = decode_cursor(cursor)?;
            (Some(at), Some(id))
        }
        None => (None, None),
    };

    let sql = format!(
        "{}
         WHERE c.post_id = $2
           AND ($3::TIMESTAMPTZ IS NULL OR (c.created_at, c.id) > ($3, $4))
         ORDER BY c.created_at, c.id
         LIMIT $5",
        comment_select()
    );
    let mut comments: Vec<Comment> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(user.user_id)
        .bind(post_id)
        .bind(after_at)
        .bind(after_id)
        .bind(limit + 1)
        .fetch_all(&state.db)
        .await?;

    let has_more = comments.len() as i64 > limit;
    comments.truncate(limit as usize);
    for comment in &mut comments {
        comment.photo_url = state.storage.url_opt(comment.photo_key.as_deref()).await?;
    }
    let next_cursor = if has_more {
        comments.last().map(|c| encode_cursor(c.created_at, c.id))
    } else {
        None
    };
    Ok(ApiResponse::ok("Comments", CommentPage { comments, next_cursor }))
}

#[derive(Debug, Deserialize)]
pub struct NewComment {
    pub body: String,
}

/// POST /api/posts/{post_id}/comments { body }
pub async fn add_comment(
    State(state): State<AppState>,
    user: ActiveUser,
    Path(post_id): Path<Uuid>,
    AppJson(input): AppJson<NewComment>,
) -> AppResult<ApiResponse<Comment>> {
    let body = input.body.trim();
    if body.is_empty() {
        return Err(AppError::validation("Write a comment first"));
    }
    if body.chars().count() > MAX_COMMENT_LEN {
        return Err(AppError::validation(format!(
            "A comment can be at most {MAX_COMMENT_LEN} characters"
        )));
    }
    ensure_post_exists(&state, user.user_id, post_id).await?;

    let comment_id = Uuid::new_v4();
    sqlx::query("INSERT INTO post_comments (id, post_id, user_id, body) VALUES ($1, $2, $3, $4)")
        .bind(comment_id)
        .bind(post_id)
        .bind(user.user_id)
        .bind(body)
        .execute(&state.db)
        .await?;

    let mut comment: Comment = sqlx::query_as(AssertSqlSafe(format!("{} WHERE c.id = $2", comment_select())))
        .bind(user.user_id)
        .bind(comment_id)
        .fetch_one(&state.db)
        .await?;
    comment.photo_url = state.storage.url_opt(comment.photo_key.as_deref()).await?;
    Ok(ApiResponse::created("Comment added", comment))
}

/// DELETE /api/posts/{post_id}/comments/{comment_id}: by the comment's
/// author or the post's author.
pub async fn delete_comment(
    State(state): State<AppState>,
    user: ActiveUser,
    Path((post_id, comment_id)): Path<(Uuid, Uuid)>,
) -> AppResult<ApiResponse<()>> {
    let deleted = sqlx::query(
        "DELETE FROM post_comments c
         USING posts p
         WHERE c.id = $1 AND c.post_id = $2 AND p.id = c.post_id
           AND (c.user_id = $3 OR p.user_id = $3)",
    )
    .bind(comment_id)
    .bind(post_id)
    .bind(user.user_id)
    .execute(&state.db)
    .await?;
    if deleted.rows_affected() == 0 {
        return Err(AppError::new(ErrorCode::NotFound, "This comment is not available"));
    }
    Ok(ApiResponse::ok("Comment deleted", ()))
}

// MARK: - Helpers

const MAX_SEARCH_LEN: usize = 50;

/// `%text%` for ILIKE, with the user's own `%`, `_` and `\` matched literally.
/// `None` when there is nothing to search for.
pub fn search_pattern(q: Option<&str>) -> Option<String> {
    let text: String = q?.trim().chars().take(MAX_SEARCH_LEN).collect();
    if text.is_empty() {
        return None;
    }
    let escaped = text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    Some(format!("%{escaped}%"))
}

async fn load_post(state: &AppState, viewer: Uuid, post_id: Uuid) -> AppResult<Post> {
    let row: Option<PostRow> = sqlx::query_as(AssertSqlSafe(format!("{} WHERE p.id = $2", post_select())))
        .bind(viewer)
        .bind(post_id)
        .fetch_optional(&state.db)
        .await?;
    let row = row.ok_or_else(post_not_found)?;
    let mut posts = with_photos(state, viewer, vec![row]).await?;
    posts.pop().ok_or_else(post_not_found)
}

async fn with_photos(state: &AppState, viewer: Uuid, rows: Vec<PostRow>) -> AppResult<Vec<Post>> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let photo_rows: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT post_id, storage_key, thumb_key FROM post_photos
         WHERE post_id = ANY($1) ORDER BY post_id, position",
    )
    .bind(&ids)
    .fetch_all(&state.db)
    .await?;

    let mut photos: HashMap<Uuid, Vec<Photo>> = HashMap::new();
    for (post_id, key, thumb_key) in photo_rows {
        photos.entry(post_id).or_default().push(Photo {
            url: state.storage.url(&key).await?,
            thumb_url: state.storage.url(thumb_key.as_deref().unwrap_or(&key)).await?,
        });
    }

    let mut posts = Vec::with_capacity(rows.len());
    for row in rows {
        posts.push(Post {
            photos: photos.remove(&row.id).unwrap_or_default(),
            id: row.id,
            is_mine: row.user_id == viewer,
            author: Author {
                user_id: row.user_id,
                full_name: row.full_name,
                age: row.age,
                city: row.city,
                profession: row.profession,
                photo_url: state.storage.url_opt(row.photo_key.as_deref()).await?,
            },
            body: row.body,
            like_count: row.like_count,
            comment_count: row.comment_count,
            liked_by_me: row.liked_by_me,
            created_at: row.created_at,
        });
    }
    Ok(posts)
}

async fn ensure_post_exists(state: &AppState, viewer: Uuid, post_id: Uuid) -> AppResult<()> {
    let exists: bool = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT 1 FROM posts p JOIN users u ON u.id = p.user_id
                        WHERE p.id = $2 AND u.status = 'active' AND {})",
        not_blocked_sql("p.user_id")
    )))
    .bind(viewer)
    .bind(post_id)
    .fetch_one(&state.db)
    .await?;
    if exists { Ok(()) } else { Err(post_not_found()) }
}

async fn remove_files(state: &AppState, photos: &[SavedPhoto]) {
    for photo in photos {
        state.storage.delete_photo(photo).await;
    }
}

fn post_not_found() -> AppError {
    AppError::new(ErrorCode::NotFound, "This post is not available")
}

/// `<RFC 3339 time with microseconds>_<uuid>`: where the last page stopped.
pub fn encode_cursor(at: DateTime<Utc>, id: Uuid) -> String {
    format!("{}_{id}", at.to_rfc3339_opts(SecondsFormat::Micros, true))
}

pub fn decode_cursor(cursor: &str) -> AppResult<(DateTime<Utc>, Uuid)> {
    let invalid = || AppError::validation("cursor is not valid, load the first page again");
    let (at, id) = cursor.rsplit_once('_').ok_or_else(invalid)?;
    let at = DateTime::parse_from_rfc3339(at).map_err(|_| invalid())?.with_timezone(&Utc);
    let id = Uuid::parse_str(id).map_err(|_| invalid())?;
    Ok((at, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_round_trips() {
        let at = DateTime::parse_from_rfc3339("2027-01-01T10:20:30.123456Z").unwrap().with_timezone(&Utc);
        let id = Uuid::new_v4();
        assert_eq!(decode_cursor(&encode_cursor(at, id)).unwrap(), (at, id));
    }

    #[test]
    fn search_pattern_escapes_wildcards() {
        assert_eq!(search_pattern(Some("  doc ")), Some("%doc%".to_string()));
        assert_eq!(search_pattern(Some("50%_off")), Some("%50\\%\\_off%".to_string()));
        assert_eq!(search_pattern(Some("   ")), None);
        assert_eq!(search_pattern(None), None);
    }

    #[test]
    fn bad_cursor_is_rejected() {
        assert!(decode_cursor("nonsense").is_err());
        assert!(decode_cursor("2027-01-01T10:20:30Z_not-a-uuid").is_err());
    }
}
