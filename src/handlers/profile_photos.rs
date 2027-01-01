//! A member's own photos: add, remove and reorder. The first is the main one.

use axum::extract::multipart::Field;
use axum::extract::{Multipart, Path, State};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::extractors::{ActiveUser, AppJson};
use crate::response::ApiResponse;
use crate::services::images;
use crate::services::storage::{Folder, SavedPhoto};
use crate::state::AppState;

pub const MAX_PHOTO_BYTES: usize = 8 * 1024 * 1024;
/// Whole multipart body: one photo plus the form around it.
pub const MAX_UPLOAD_BYTES: usize = MAX_PHOTO_BYTES + 64 * 1024;
const MAX_PROFILE_PHOTOS: i64 = 6;

/// SQL for the main photo's thumbnail key; NULL when there is no photo.
/// `user_id` is a column name, never user input.
pub fn main_photo_sql(user_id: &str) -> String {
    format!(
        "(SELECT ph.thumb_key FROM profile_photos ph
          WHERE ph.user_id = {user_id} AND ph.position = 0)"
    )
}

#[derive(Debug, Serialize)]
pub struct ProfilePhoto {
    pub id: Uuid,
    pub url: String,
    pub thumb_url: String,
}

#[derive(Debug, Serialize)]
pub struct ProfilePhotos {
    /// In display order; the first is the main photo.
    pub photos: Vec<ProfilePhoto>,
}

/// GET /api/profiles/me/photos
pub async fn list(
    State(state): State<AppState>,
    user: ActiveUser,
) -> AppResult<ApiResponse<ProfilePhotos>> {
    respond(&state, user.user_id, "Photos").await
}

/// POST /api/profiles/me/photos, multipart/form-data: one `photo` file part
/// (JPEG, PNG or WebP, 8 MB). It is added after the existing photos.
pub async fn add(
    State(state): State<AppState>,
    user: ActiveUser,
    mut multipart: Multipart,
) -> AppResult<ApiResponse<ProfilePhotos>> {
    let mut bytes: Option<Vec<u8>> = None;
    while let Some(field) = multipart.next_field().await.map_err(bad_upload)? {
        if field.name() == Some("photo") {
            if bytes.is_some() {
                return Err(AppError::validation("Add one photo at a time"));
            }
            bytes = Some(read_photo(field).await?);
        }
    }
    let bytes = bytes.ok_or_else(|| AppError::validation("Choose a photo first"))?;

    // Checked again below; this avoids the work when the profile is full.
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM profile_photos WHERE user_id = $1")
        .bind(user.user_id)
        .fetch_one(&state.db)
        .await?;
    if count >= MAX_PROFILE_PHOTOS {
        return Err(too_many());
    }

    let photo = images::process(bytes, &state.image_permits).await?;
    let saved = state.storage.save_photo(Folder::Profiles, photo).await?;
    if let Err(err) = insert(&state, user.user_id, &saved).await {
        state.storage.delete_photo(&saved).await;
        return Err(err);
    }
    respond(&state, user.user_id, "Photo added").await
}

async fn insert(state: &AppState, user_id: Uuid, photo: &SavedPhoto) -> AppResult<()> {
    let mut tx = state.db.begin().await?;
    lock_photos(&mut tx, user_id).await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM profile_photos WHERE user_id = $1")
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;
    if count >= MAX_PROFILE_PHOTOS {
        return Err(too_many());
    }
    sqlx::query(
        "INSERT INTO profile_photos (id, user_id, storage_key, thumb_key, position)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(user_id)
    .bind(&photo.key)
    .bind(&photo.thumb_key)
    .bind(count as i16)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// DELETE /api/profiles/me/photos/{photo_id}: the next photo becomes the main
/// one when the main photo is removed.
pub async fn remove(
    State(state): State<AppState>,
    user: ActiveUser,
    Path(photo_id): Path<Uuid>,
) -> AppResult<ApiResponse<ProfilePhotos>> {
    let mut tx = state.db.begin().await?;
    lock_photos(&mut tx, user.user_id).await?;
    let deleted: Option<(String, String)> = sqlx::query_as(
        "DELETE FROM profile_photos WHERE id = $1 AND user_id = $2
         RETURNING storage_key, thumb_key",
    )
    .bind(photo_id)
    .bind(user.user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let (key, thumb_key) = deleted
        .ok_or_else(|| AppError::new(ErrorCode::NotFound, "This photo is not available"))?;
    sqlx::query(
        "UPDATE profile_photos p SET position = o.position
         FROM (SELECT id, ROW_NUMBER() OVER (ORDER BY position) - 1 AS position
               FROM profile_photos WHERE user_id = $1) o
         WHERE p.id = o.id",
    )
    .bind(user.user_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    state.storage.delete_photo(&SavedPhoto { key, thumb_key }).await;
    respond(&state, user.user_id, "Photo removed").await
}

#[derive(Debug, Deserialize)]
pub struct PhotoOrder {
    pub photo_ids: Vec<Uuid>,
}

/// PUT /api/profiles/me/photos/order { photo_ids }: every photo, in the new order.
pub async fn reorder(
    State(state): State<AppState>,
    user: ActiveUser,
    AppJson(body): AppJson<PhotoOrder>,
) -> AppResult<ApiResponse<ProfilePhotos>> {
    let mut tx = state.db.begin().await?;
    lock_photos(&mut tx, user.user_id).await?;
    let mut current: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM profile_photos WHERE user_id = $1")
            .bind(user.user_id)
            .fetch_all(&mut *tx)
            .await?;
    let mut wanted = body.photo_ids.clone();
    current.sort();
    wanted.sort();
    if current != wanted {
        return Err(AppError::validation("photo_ids must list each of your photos once"));
    }
    sqlx::query(
        "UPDATE profile_photos p SET position = o.position - 1
         FROM UNNEST($2::UUID[]) WITH ORDINALITY AS o(id, position)
         WHERE p.id = o.id AND p.user_id = $1",
    )
    .bind(user.user_id)
    .bind(&body.photo_ids)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    respond(&state, user.user_id, "Photo order saved").await
}

/// Two changes at once from the same member would clash on positions.
async fn lock_photos(conn: &mut PgConnection, user_id: Uuid) -> AppResult<()> {
    sqlx::query("SELECT 1 FROM users WHERE id = $1 FOR UPDATE").bind(user_id).execute(conn).await?;
    Ok(())
}

async fn respond(
    state: &AppState,
    user_id: Uuid,
    message: &str,
) -> AppResult<ApiResponse<ProfilePhotos>> {
    let photos = load_photos(state, user_id).await?;
    Ok(ApiResponse::ok(message, ProfilePhotos { photos }))
}

pub async fn load_photos(state: &AppState, user_id: Uuid) -> AppResult<Vec<ProfilePhoto>> {
    let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, storage_key, thumb_key FROM profile_photos
         WHERE user_id = $1 ORDER BY position",
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await?;
    let mut photos = Vec::with_capacity(rows.len());
    for (id, key, thumb_key) in rows {
        photos.push(ProfilePhoto {
            id,
            url: state.storage.url(&key).await?,
            thumb_url: state.storage.url(&thumb_key).await?,
        });
    }
    Ok(photos)
}

// MARK: - Upload helpers, shared with posts

pub async fn read_photo(field: Field<'_>) -> AppResult<Vec<u8>> {
    let bytes = field.bytes().await.map_err(bad_upload)?;
    if bytes.len() > MAX_PHOTO_BYTES {
        return Err(AppError::validation("Each photo must be 8 MB or smaller"));
    }
    Ok(bytes.to_vec())
}

pub fn bad_upload(err: axum::extract::multipart::MultipartError) -> AppError {
    if err.status() == axum::http::StatusCode::PAYLOAD_TOO_LARGE {
        return AppError::new(ErrorCode::PayloadTooLarge, "The photos are too large");
    }
    AppError::validation(format!("Could not read the upload: {}", err.body_text()))
}

fn too_many() -> AppError {
    AppError::validation(format!("You can add at most {MAX_PROFILE_PHOTOS} photos"))
}
