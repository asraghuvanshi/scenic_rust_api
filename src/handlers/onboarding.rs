//! Signup step 2: saves the whole profile in one transaction, so a failure
//! part-way leaves nothing half saved.

use axum::{Json, extract::State};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::extractors::{AppJson, AuthUser};
use crate::models::choices::Purpose;
use crate::models::onboarding::{
    BasicsRequest, CareerRequest, DatingDetailsRequest, LocationRequest, MatrimonyDetailsRequest,
    ProfileRequest, Progress, STEP_PROFILE,
};
use crate::state::AppState;
use crate::utils::validate::clean_optional;

/// `GET /api/signup/status`
pub async fn status(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Progress>> {
    let mut conn = state.db.acquire().await?;
    let account = load_account(&mut conn, user.user_id).await?;
    Ok(Json(Progress::new(
        account.purpose,
        account.completed_step,
        account.email_verified,
    )))
}

/// `PUT /api/signup/profile`: basics, location, career and the purpose's details.
pub async fn save_profile(
    State(state): State<AppState>,
    user: AuthUser,
    AppJson(body): AppJson<ProfileRequest>,
) -> AppResult<Json<Progress>> {
    let mut tx = state.db.begin().await?;
    let account = load_account(&mut tx, user.user_id).await?;
    if !account.email_verified {
        return Err(AppError::Forbidden(
            "Please verify your email before filling in your profile".to_string(),
        ));
    }
    body.validate(account.purpose)?;

    // Basics first: it creates the profiles row that location and career update.
    save_basics(&mut tx, user.user_id, &body.basics).await?;
    save_location(&mut tx, user.user_id, &body.location).await?;
    save_career(&mut tx, user.user_id, &body.career).await?;
    match (&body.dating_details, &body.matrimony_details) {
        (Some(d), _) => save_dating_details(&mut tx, user.user_id, d).await?,
        (_, Some(m)) => save_matrimony_details(&mut tx, user.user_id, m).await?,
        // `validate` guarantees one of them is present.
        (None, None) => unreachable!("validated above"),
    }

    let progress = mark_profile_done(&mut tx, user.user_id, account.purpose).await?;
    tx.commit().await?;
    Ok(Json(progress))
}

/// Creates the profile row. Upsert, because a finished step may be sent again to edit it.
async fn save_basics(conn: &mut PgConnection, user_id: Uuid, b: &BasicsRequest) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO profiles (user_id, full_name, gender, date_of_birth, height_cm)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (user_id) DO UPDATE SET
            full_name = EXCLUDED.full_name,
            gender = EXCLUDED.gender,
            date_of_birth = EXCLUDED.date_of_birth,
            height_cm = EXCLUDED.height_cm,
            updated_at = NOW()",
    )
    .bind(user_id)
    .bind(b.full_name.trim())
    .bind(b.gender.as_str())
    .bind(b.date_of_birth)
    .bind(b.height_cm)
    .execute(conn)
    .await?;
    Ok(())
}

/// The profile row exists: `save_basics` runs first.
async fn save_location(conn: &mut PgConnection, user_id: Uuid, b: &LocationRequest) -> AppResult<()> {
    sqlx::query(
        "UPDATE profiles
         SET city = $2, state = $3, country = $4, latitude = $5, longitude = $6,
             updated_at = NOW()
         WHERE user_id = $1",
    )
    .bind(user_id)
    .bind(b.city.trim())
    .bind(b.state.trim())
    .bind(b.country.trim())
    .bind(b.latitude)
    .bind(b.longitude)
    .execute(conn)
    .await?;
    Ok(())
}

async fn save_career(conn: &mut PgConnection, user_id: Uuid, b: &CareerRequest) -> AppResult<()> {
    sqlx::query(
        "UPDATE profiles
         SET education = $2, job_title = $3, company_name = $4, industry = $5,
             annual_income_lpa = $6, updated_at = NOW()
         WHERE user_id = $1",
    )
    .bind(user_id)
    .bind(b.education.trim())
    .bind(b.job_title.trim())
    .bind(clean_optional(&b.company_name))
    .bind(b.industry.trim())
    .bind(b.annual_income_lpa)
    .execute(conn)
    .await?;
    Ok(())
}

async fn save_dating_details(
    conn: &mut PgConnection,
    user_id: Uuid,
    b: &DatingDetailsRequest,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO dating_details
            (user_id, interested_in, relationship_goal, bio, drinking, smoking)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (user_id) DO UPDATE SET
            interested_in = EXCLUDED.interested_in,
            relationship_goal = EXCLUDED.relationship_goal,
            bio = EXCLUDED.bio,
            drinking = EXCLUDED.drinking,
            smoking = EXCLUDED.smoking,
            updated_at = NOW()",
    )
    .bind(user_id)
    .bind(b.interested_in.as_str())
    .bind(b.relationship_goal.as_str())
    .bind(clean_optional(&b.bio))
    .bind(b.drinking.map(|h| h.as_str()))
    .bind(b.smoking.map(|h| h.as_str()))
    .execute(conn)
    .await?;
    Ok(())
}

async fn save_matrimony_details(
    conn: &mut PgConnection,
    user_id: Uuid,
    b: &MatrimonyDetailsRequest,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO matrimony_details
            (user_id, religion, community, mother_tongue, marital_status,
             has_children, diet, family_type)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (user_id) DO UPDATE SET
            religion = EXCLUDED.religion,
            community = EXCLUDED.community,
            mother_tongue = EXCLUDED.mother_tongue,
            marital_status = EXCLUDED.marital_status,
            has_children = EXCLUDED.has_children,
            diet = EXCLUDED.diet,
            family_type = EXCLUDED.family_type,
            updated_at = NOW()",
    )
    .bind(user_id)
    .bind(b.religion.trim())
    .bind(clean_optional(&b.community))
    .bind(b.mother_tongue.trim())
    .bind(b.marital_status.as_str())
    .bind(b.has_children())
    .bind(b.diet.as_str())
    .bind(b.family_type.map(|f| f.as_str()))
    .execute(conn)
    .await?;
    Ok(())
}

pub struct Account {
    pub email: String,
    pub purpose: Purpose,
    pub completed_step: i16,
    pub email_verified: bool,
}

/// `FOR UPDATE` locks the user row until commit, so two profile saves sent
/// at the same moment for one user cannot interleave.
pub async fn load_account(conn: &mut PgConnection, user_id: Uuid) -> AppResult<Account> {
    let row: Option<(String, String, i16, bool)> = sqlx::query_as(
        "SELECT email, purpose, completed_step, email_verified_at IS NOT NULL
         FROM users WHERE id = $1 FOR UPDATE",
    )
    .bind(user_id)
    .fetch_optional(conn)
    .await?;

    // Token is valid but the account was deleted.
    let (email, purpose, completed_step, email_verified) = row.ok_or_else(|| {
        AppError::Unauthorized("Account not found, please sign up again".to_string())
    })?;

    let purpose = Purpose::from_db(&purpose)
        .ok_or_else(|| AppError::Internal(format!("Unknown purpose in database: {purpose}")))?;
    Ok(Account { email, purpose, completed_step, email_verified })
}

async fn mark_profile_done(
    conn: &mut PgConnection,
    user_id: Uuid,
    purpose: Purpose,
) -> AppResult<Progress> {
    sqlx::query(
        "UPDATE users
         SET completed_step = $2, status = 'active', updated_at = NOW()
         WHERE id = $1",
    )
    .bind(user_id)
    .bind(STEP_PROFILE)
    .execute(conn)
    .await?;

    // Only reachable with a verified email (checked in `save_profile`).
    Ok(Progress::new(purpose, STEP_PROFILE, true))
}
