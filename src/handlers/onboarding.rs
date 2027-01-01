use axum::extract::State;
use chrono::NaiveDate;
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::extractors::{AppJson, AuthUser};
use crate::models::onboarding::{
    BasicsRequest, CareerRequest, LocationRequest, MatrimonyRequest, ProfileRequest, Progress,
    STEP_PROFILE,
};
use crate::response::ApiResponse;
use crate::state::AppState;
use crate::utils::validate::clean_optional;

/// PUT /api/signup/profile (signup step 3) and PUT /api/profile (editing it
/// later): the whole profile, replacing what was there.
pub async fn save_profile(
    State(state): State<AppState>,
    user: AuthUser,
    AppJson(body): AppJson<ProfileRequest>,
) -> AppResult<ApiResponse<Progress>> {
    let mut tx = state.db.begin().await?;
    let account = load_account(&mut tx, user.user_id).await?;
    if !account.email_verified {
        return Err(AppError::new(
            ErrorCode::EmailNotVerified,
            "Please verify your email before filling in your profile",
        ));
    }
    body.validate()?;

    save_basics(&mut tx, user.user_id, &body.basics).await?;
    save_location(&mut tx, user.user_id, &body.location).await?;
    save_career(&mut tx, user.user_id, &body.career).await?;
    save_matrimony_details(&mut tx, user.user_id, &body.matrimony).await?;

    let progress = mark_profile_done(&mut tx, user.user_id).await?;
    tx.commit().await?;
    Ok(ApiResponse::ok("Profile saved", progress))
}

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

async fn save_location(conn: &mut PgConnection, user_id: Uuid, b: &LocationRequest) -> AppResult<()> {
    sqlx::query(
        "UPDATE profiles
         SET city = $2, state = $3, country = $4,
             -- Not sent: keep the position the phone last reported.
             latitude = COALESCE($5, latitude), longitude = COALESCE($6, longitude),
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
    if let Some(id) = b.profession_id {
        let listed: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM professions WHERE id = $1 AND is_active)",
        )
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
        if !listed {
            return Err(AppError::validation(
                "That profession is not in the list, please choose again",
            ));
        }
    }

    sqlx::query(
        "UPDATE profiles
         SET education = $2, profession_id = $3, profession_other = $4, company_name = $5,
             annual_income_lpa = $6, updated_at = NOW()
         WHERE user_id = $1",
    )
    .bind(user_id)
    .bind(b.education.trim())
    .bind(b.profession_id)
    .bind(clean_optional(&b.profession_other))
    .bind(clean_optional(&b.company_name))
    .bind(b.annual_income_lpa)
    .execute(conn)
    .await?;
    Ok(())
}

async fn save_matrimony_details(
    conn: &mut PgConnection,
    user_id: Uuid,
    b: &MatrimonyRequest,
) -> AppResult<()> {
    sqlx::query(
        "INSERT INTO matrimony_details
            (user_id, profile_created_by, marital_status, children, religion, caste,
             mother_tongue, manglik, diet, drinking, smoking, family_type, family_values,
             family_status, father_occupation, mother_occupation, brothers, sisters, about_me)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19)
         ON CONFLICT (user_id) DO UPDATE SET
            profile_created_by = EXCLUDED.profile_created_by,
            marital_status = EXCLUDED.marital_status,
            children = EXCLUDED.children,
            religion = EXCLUDED.religion,
            caste = EXCLUDED.caste,
            mother_tongue = EXCLUDED.mother_tongue,
            manglik = EXCLUDED.manglik,
            diet = EXCLUDED.diet,
            drinking = EXCLUDED.drinking,
            smoking = EXCLUDED.smoking,
            family_type = EXCLUDED.family_type,
            family_values = EXCLUDED.family_values,
            family_status = EXCLUDED.family_status,
            father_occupation = EXCLUDED.father_occupation,
            mother_occupation = EXCLUDED.mother_occupation,
            brothers = EXCLUDED.brothers,
            sisters = EXCLUDED.sisters,
            about_me = EXCLUDED.about_me,
            updated_at = NOW()",
    )
    .bind(user_id)
    .bind(b.profile_created_by.as_str())
    .bind(b.marital_status.as_str())
    .bind(b.children.map(|c| c.as_str()))
    .bind(b.religion.as_str())
    .bind(clean_optional(&b.caste))
    .bind(b.mother_tongue.as_str())
    .bind(b.manglik.map(|m| m.as_str()))
    .bind(b.diet.as_str())
    .bind(b.drinking.map(|h| h.as_str()))
    .bind(b.smoking.map(|h| h.as_str()))
    .bind(b.family_type.as_str())
    .bind(b.family_values.as_str())
    .bind(b.family_status.map(|f| f.as_str()))
    .bind(clean_optional(&b.father_occupation))
    .bind(clean_optional(&b.mother_occupation))
    .bind(b.brothers)
    .bind(b.sisters)
    .bind(clean_optional(&b.about_me))
    .execute(conn)
    .await?;
    Ok(())
}

/// The fields of `ProfileRequest`, as saved: the app can prefill its form with
/// this and send it back.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct EditableProfile {
    pub full_name: String,
    pub gender: String,
    pub date_of_birth: NaiveDate,
    pub height_cm: Option<i16>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub country: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub education: Option<String>,
    pub profession_id: Option<i16>,
    pub profession_other: Option<String>,
    pub company_name: Option<String>,
    pub annual_income_lpa: Option<i32>,
    pub profile_created_by: String,
    pub marital_status: String,
    pub children: Option<String>,
    pub religion: String,
    pub caste: Option<String>,
    pub mother_tongue: String,
    pub manglik: Option<String>,
    pub diet: String,
    pub drinking: Option<String>,
    pub smoking: Option<String>,
    pub family_type: String,
    pub family_values: String,
    pub family_status: Option<String>,
    pub father_occupation: Option<String>,
    pub mother_occupation: Option<String>,
    pub brothers: Option<i16>,
    pub sisters: Option<i16>,
    pub about_me: Option<String>,
}

/// GET /api/profile: your own profile, for the edit form.
pub async fn editable_profile(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<ApiResponse<EditableProfile>> {
    let profile: Option<EditableProfile> = sqlx::query_as(
        "SELECT p.full_name, p.gender, p.date_of_birth, p.height_cm, p.city, p.state, p.country,
                p.latitude, p.longitude, p.education, p.profession_id, p.profession_other,
                p.company_name, p.annual_income_lpa,
                m.profile_created_by, m.marital_status, m.children, m.religion, m.caste,
                m.mother_tongue, m.manglik, m.diet, m.drinking, m.smoking, m.family_type,
                m.family_values, m.family_status, m.father_occupation, m.mother_occupation,
                m.brothers, m.sisters, m.about_me
         FROM profiles p
         JOIN matrimony_details m ON m.user_id = p.user_id
         WHERE p.user_id = $1",
    )
    .bind(user.user_id)
    .fetch_optional(&state.db)
    .await?;
    let profile = profile.ok_or_else(|| {
        AppError::new(ErrorCode::ProfileIncomplete, "Please complete your profile first")
    })?;
    Ok(ApiResponse::ok("Your profile", profile))
}

pub struct Account {
    pub email: String,
    pub completed_step: i16,
    pub email_verified: bool,
}

pub async fn load_account(conn: &mut PgConnection, user_id: Uuid) -> AppResult<Account> {
    let row: Option<(String, i16, bool)> = sqlx::query_as(
        "SELECT email, completed_step, email_verified_at IS NOT NULL
         FROM users WHERE id = $1 FOR UPDATE",
    )
    .bind(user_id)
    .fetch_optional(conn)
    .await?;

    let (email, completed_step, email_verified) = row.ok_or_else(|| {
        AppError::new(ErrorCode::AccountNotFound, "Account not found, please sign up again")
    })?;

    Ok(Account { email, completed_step, email_verified })
}

async fn mark_profile_done(conn: &mut PgConnection, user_id: Uuid) -> AppResult<Progress> {
    sqlx::query(
        "UPDATE users
         SET completed_step = $2, status = 'active', updated_at = NOW()
         WHERE id = $1",
    )
    .bind(user_id)
    .bind(STEP_PROFILE)
    .execute(conn)
    .await?;

    Ok(Progress::new(STEP_PROFILE, true))
}
