//! Location, profile suggestions and viewing a profile.

use axum::extract::{Path, Query, State};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::AssertSqlSafe;
use uuid::Uuid;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::extractors::{ActiveUser, AppJson, AuthUser};
use crate::handlers::profile_photos::{ProfilePhoto, load_photos, main_photo_sql};
use crate::handlers::safety::not_blocked_sql;
use crate::response::ApiResponse;
use crate::state::AppState;
use crate::utils::validate::{MAX_SHORT_TEXT_LEN, clean_optional, optional_text};

// Spliced into queries with format! (hence AssertSqlSafe); user values are
// always bound parameters.
/// Great-circle distance in km between the row `p` and the viewer `me`;
/// NULL when either has no location.
const DISTANCE_KM_SQL: &str = "CASE WHEN me.latitude IS NULL OR p.latitude IS NULL THEN NULL ELSE
    6371 * 2 * ASIN(SQRT(
        POWER(SIN(RADIANS(p.latitude - me.latitude) / 2), 2) +
        COS(RADIANS(me.latitude)) * COS(RADIANS(p.latitude)) *
        POWER(SIN(RADIANS(p.longitude - me.longitude) / 2), 2)
    )) END";

const DEFAULT_PAGE_SIZE: i64 = 20;
const MAX_PAGE_SIZE: i64 = 50;

// MARK: - Location

#[derive(Debug, Deserialize)]
pub struct LocationUpdate {
    pub latitude: f64,
    pub longitude: f64,
    /// From the phone's reverse geocoding. Left as they are when not sent.
    pub city: Option<String>,
    pub state: Option<String>,
    pub country: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct LocationSaved {
    pub city: Option<String>,
    pub state: Option<String>,
    pub country: Option<String>,
    pub updated_at: DateTime<Utc>,
}

/// PUT /api/profile/location: the phone sends its GPS position.
/// Other users never see the coordinates, only a rounded distance.
pub async fn update_location(
    State(state): State<AppState>,
    user: AuthUser,
    AppJson(body): AppJson<LocationUpdate>,
) -> AppResult<ApiResponse<LocationSaved>> {
    if !(-90.0..=90.0).contains(&body.latitude) || !(-180.0..=180.0).contains(&body.longitude) {
        return Err(AppError::validation("latitude or longitude is out of range"));
    }
    optional_text("city", &body.city, MAX_SHORT_TEXT_LEN)?;
    optional_text("state", &body.state, MAX_SHORT_TEXT_LEN)?;
    optional_text("country", &body.country, MAX_SHORT_TEXT_LEN)?;

    let row: Option<(Option<String>, Option<String>, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "UPDATE profiles
         SET latitude = $2, longitude = $3,
             city = COALESCE($4, city), state = COALESCE($5, state), country = COALESCE($6, country),
             location_updated_at = NOW(), updated_at = NOW()
         WHERE user_id = $1
         RETURNING city, state, country, location_updated_at",
    )
    .bind(user.user_id)
    .bind(body.latitude)
    .bind(body.longitude)
    .bind(clean_optional(&body.city))
    .bind(clean_optional(&body.state))
    .bind(clean_optional(&body.country))
    .fetch_optional(&state.db)
    .await?;

    let (city, state_name, country, updated_at) = row.ok_or_else(|| {
        AppError::new(ErrorCode::ProfileIncomplete, "Please complete your profile first")
    })?;
    Ok(ApiResponse::ok(
        "Location saved",
        LocationSaved { city, state: state_name, country, updated_at },
    ))
}

// MARK: - Suggestions

/// What a suggestion card and a post's author line show.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ProfileCard {
    pub user_id: Uuid,
    pub full_name: String,
    pub age: i32,
    pub height_cm: Option<i16>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub profession: Option<String>,
    pub education: Option<String>,
    pub religion: Option<String>,
    pub mother_tongue: Option<String>,
    pub marital_status: Option<String>,
    pub about_me: Option<String>,
    /// Thumbnail of the main photo; `null` when there is none.
    #[sqlx(skip)]
    pub photo_url: Option<String>,
    #[serde(skip)]
    photo_key: Option<String>,
    /// Rounded to 1 km; `null` when either side has no location.
    pub distance_km: Option<f64>,
    pub interest_id: Option<Uuid>,
    /// Which button to show, see `INTEREST_JOIN`.
    pub interest_state: String,
}

impl ProfileCard {
    /// Fills in `photo_url`; call it after loading cards from the database.
    pub async fn load_photo(&mut self, state: &AppState) -> AppResult<()> {
        self.photo_url = state.storage.url_opt(self.photo_key.as_deref()).await?;
        Ok(())
    }
}

/// Where things stand between the viewer `$1` and the member `p`:
/// `none` (can send), `sent`, `received`, `connected`, or `declined` (they said
/// no to the viewer). Someone the viewer declined is `none`: the viewer may
/// still change their mind and send one.
const INTEREST_JOIN: &str = "
    LEFT JOIN LATERAL (
        SELECT i2.id, CASE WHEN i2.status = 'accepted' THEN 'connected'
                           WHEN i2.status = 'declined' THEN 'declined'
                           WHEN i2.sender_id = $1 THEN 'sent'
                           ELSE 'received' END AS state
        FROM interests i2
        WHERE (i2.sender_id = $1 AND i2.receiver_id = p.user_id AND i2.status <> 'withdrawn')
           OR (i2.sender_id = p.user_id AND i2.receiver_id = $1
               AND i2.status IN ('pending', 'accepted'))
        ORDER BY i2.status = 'accepted' DESC, i2.status = 'pending' DESC
        LIMIT 1
    ) it ON TRUE";

/// The columns of `ProfileCard`. The query needs the member's profile as `p`,
/// the viewer's as `me`, their id as `$1`, and `card_joins`.
pub fn card_columns() -> String {
    format!(
        "p.user_id, p.full_name,
         EXTRACT(YEAR FROM AGE(p.date_of_birth))::INT AS age,
         p.height_cm, p.city, p.state,
         COALESCE(pf.name, p.profession_other) AS profession,
         p.education, m.religion, m.mother_tongue, m.marital_status, m.about_me,
         {main_photo} AS photo_key,
         ROUND(({DISTANCE_KM_SQL})::NUMERIC)::FLOAT8 AS distance_km,
         it.id AS interest_id, COALESCE(it.state, 'none') AS interest_state",
        main_photo = main_photo_sql("p.user_id"),
    )
}

/// Leaves out members who are not active, or blocked either way.
pub fn card_joins() -> String {
    format!(
        "JOIN users u ON u.id = p.user_id AND u.status = 'active' AND {not_blocked}
         LEFT JOIN matrimony_details m ON m.user_id = p.user_id
         LEFT JOIN professions pf ON pf.id = p.profession_id
         {INTEREST_JOIN}",
        not_blocked = not_blocked_sql("p.user_id"),
    )
}

#[derive(Debug, Deserialize)]
pub struct PageQuery {
    /// Search text, matched in name, city, state, profession or education.
    pub q: Option<String>,
    pub page: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct SuggestionPage {
    pub profiles: Vec<ProfileCard>,
    /// `null` when there are no more.
    pub next_page: Option<i64>,
}

/// GET /api/suggestions?q=&page=0&limit=20: active profiles of the opposite
/// gender, nearest first, then the newest members.
pub async fn suggestions(
    State(state): State<AppState>,
    user: ActiveUser,
    Query(query): Query<PageQuery>,
) -> AppResult<ApiResponse<SuggestionPage>> {
    let limit = query.limit.unwrap_or(DEFAULT_PAGE_SIZE).clamp(1, MAX_PAGE_SIZE);
    let page = query.page.unwrap_or(0).max(0);

    let sql = format!(
        "WITH me AS (SELECT gender, latitude, longitude FROM profiles WHERE user_id = $1)
         SELECT {columns}
         FROM profiles p
         JOIN me ON p.gender = CASE me.gender WHEN 'male' THEN 'female' WHEN 'female' THEN 'male' END
         {joins}
         WHERE p.user_id <> $1
           AND ($4::TEXT IS NULL OR p.full_name ILIKE $4 OR p.city ILIKE $4 OR p.state ILIKE $4
                OR COALESCE(pf.name, p.profession_other) ILIKE $4 OR p.education ILIKE $4)
         ORDER BY distance_km ASC NULLS LAST, u.created_at DESC, p.user_id
         LIMIT $2 OFFSET $3",
        columns = card_columns(),
        joins = card_joins(),
    );
    // One extra row tells whether there is a next page.
    let mut profiles: Vec<ProfileCard> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(user.user_id)
        .bind(limit + 1)
        .bind(page * limit)
        .bind(crate::handlers::posts::search_pattern(query.q.as_deref()))
        .fetch_all(&state.db)
        .await?;

    let has_more = profiles.len() as i64 > limit;
    profiles.truncate(limit as usize);
    for profile in &mut profiles {
        profile.load_photo(&state).await?;
    }
    Ok(ApiResponse::ok(
        "Suggestions",
        SuggestionPage { profiles, next_page: has_more.then_some(page + 1) },
    ))
}

// MARK: - Viewing a profile

/// Everything another member may see. Email, phone and exact location are
/// never included.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct PublicProfile {
    pub user_id: Uuid,
    pub full_name: String,
    pub gender: String,
    pub age: i32,
    pub date_of_birth: NaiveDate,
    pub height_cm: Option<i16>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub country: Option<String>,
    pub education: Option<String>,
    pub profession: Option<String>,
    pub company_name: Option<String>,
    pub annual_income_lpa: Option<i32>,
    pub profile_created_by: Option<String>,
    pub marital_status: Option<String>,
    pub children: Option<String>,
    pub religion: Option<String>,
    pub caste: Option<String>,
    pub mother_tongue: Option<String>,
    pub manglik: Option<String>,
    pub diet: Option<String>,
    pub drinking: Option<String>,
    pub smoking: Option<String>,
    pub family_type: Option<String>,
    pub family_values: Option<String>,
    pub family_status: Option<String>,
    pub father_occupation: Option<String>,
    pub mother_occupation: Option<String>,
    pub brothers: Option<i16>,
    pub sisters: Option<i16>,
    pub about_me: Option<String>,
    pub distance_km: Option<f64>,
    /// The first is the main photo.
    #[sqlx(skip)]
    pub photos: Vec<ProfilePhoto>,
    pub post_count: i64,
    pub is_me: bool,
    pub interest_id: Option<Uuid>,
    /// As in `ProfileCard`; always `none` on your own profile.
    pub interest_state: String,
}

/// GET /api/profiles/me
pub async fn my_profile(
    State(state): State<AppState>,
    user: ActiveUser,
) -> AppResult<ApiResponse<PublicProfile>> {
    load_profile(&state, user.user_id, user.user_id).await
}

/// GET /api/profiles/{user_id}
pub async fn profile(
    State(state): State<AppState>,
    user: ActiveUser,
    Path(user_id): Path<Uuid>,
) -> AppResult<ApiResponse<PublicProfile>> {
    load_profile(&state, user.user_id, user_id).await
}

async fn load_profile(
    state: &AppState,
    viewer: Uuid,
    user_id: Uuid,
) -> AppResult<ApiResponse<PublicProfile>> {
    let sql = format!(
        "WITH me AS (SELECT latitude, longitude FROM profiles WHERE user_id = $1)
         SELECT p.user_id, p.full_name, p.gender,
                EXTRACT(YEAR FROM AGE(p.date_of_birth))::INT AS age, p.date_of_birth,
                p.height_cm, p.city, p.state, p.country, p.education,
                COALESCE(pf.name, p.profession_other) AS profession,
                p.company_name, p.annual_income_lpa,
                m.profile_created_by, m.marital_status, m.children, m.religion, m.caste,
                m.mother_tongue, m.manglik, m.diet, m.drinking, m.smoking, m.family_type,
                m.family_values, m.family_status, m.father_occupation, m.mother_occupation,
                m.brothers, m.sisters, m.about_me,
                CASE WHEN p.user_id = $1 THEN NULL
                     ELSE ROUND(({DISTANCE_KM_SQL})::NUMERIC)::FLOAT8 END AS distance_km,
                (SELECT COUNT(*) FROM posts WHERE posts.user_id = p.user_id) AS post_count,
                p.user_id = $1 AS is_me,
                it.id AS interest_id, COALESCE(it.state, 'none') AS interest_state
         FROM profiles p
         CROSS JOIN me
         JOIN users u ON u.id = p.user_id AND u.status = 'active'
         LEFT JOIN matrimony_details m ON m.user_id = p.user_id
         LEFT JOIN professions pf ON pf.id = p.profession_id
         {INTEREST_JOIN}
         WHERE p.user_id = $2 AND {not_blocked}",
        not_blocked = not_blocked_sql("p.user_id"),
    );
    let profile: Option<PublicProfile> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(viewer)
        .bind(user_id)
        .fetch_optional(&state.db)
        .await?;

    let mut profile = profile
        .ok_or_else(|| AppError::new(ErrorCode::NotFound, "This profile is not available"))?;
    profile.photos = load_photos(state, user_id).await?;
    Ok(ApiResponse::ok("Profile", profile))
}
