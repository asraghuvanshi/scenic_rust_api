//! Signup step 1 (create account) and login.

use axum::{Json, extract::State, http::StatusCode};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::extractors::AppJson;
use crate::models::auth::{AuthResponse, LoginRequest, SignupRequest, normalize_phone};
use crate::models::choices::Purpose;
use crate::models::onboarding::{Progress, STEP_ACCOUNT};
use crate::services::otp;
use crate::state::AppState;
use crate::utils::{jwt, password};

pub async fn signup(
    State(state): State<AppState>,
    AppJson(body): AppJson<SignupRequest>,
) -> AppResult<(StatusCode, Json<AuthResponse>)> {
    body.validate()?;

    let email = body.email.trim().to_lowercase();
    let phone = normalize_phone(&body.phone)
        .ok_or_else(|| AppError::BadRequest("Invalid phone".to_string()))?;

    let password_hash =
        password::hash_password(body.password.clone(), &state.hashing_permits).await?;

    let user_id = Uuid::new_v4();

    let insert = sqlx::query(
        "INSERT INTO users
            (id, email, phone, password_hash, purpose, profile_created_by,
             status, completed_step, terms_accepted_at)
         VALUES ($1, $2, $3, $4, $5, $6, 'onboarding', $7, NOW())",
    )
    .bind(user_id)
    .bind(&email)
    .bind(&phone)
    .bind(&password_hash)
    .bind(body.purpose.as_str())
    .bind(body.created_by().as_str())
    .bind(STEP_ACCOUNT)
    .execute(&state.db)
    .await;

    // Tell the user which of email/phone is already taken.
    if let Err(err) = insert {
        if let Some(db_err) = err.as_database_error() {
            if db_err.is_unique_violation() {
                let message = match db_err.constraint() {
                    Some("users_phone_key") => "An account with this phone number already exists",
                    _ => "An account with this email already exists",
                };
                return Err(AppError::Conflict(message.to_string()));
            }
        }
        return Err(err.into());
    }

    tracing::info!(%user_id, purpose = body.purpose.as_str(), "New account created");

    // The account exists either way: if the email fails, the app shows the
    // code screen and the user taps "resend" (POST /api/auth/email/send-otp).
    if let Err(err) = otp::send_code(&state, user_id, &email).await {
        tracing::warn!(%user_id, "Signup OTP email not sent: {err:?}");
    }

    let response = AuthResponse {
        token: jwt::create_token(user_id, &state.config)?,
        user_id,
        email,
        progress: Progress::new(body.purpose, STEP_ACCOUNT, false),
    };
    Ok((StatusCode::CREATED, Json(response)))
}

/// `POST /api/auth/login`. Also returns signup progress, so a user who left
/// halfway resumes at the right step.
///
/// Unknown email and wrong password give the same error, so login cannot be
/// used to find out which emails are registered.
pub async fn login(
    State(state): State<AppState>,
    AppJson(body): AppJson<LoginRequest>,
) -> AppResult<Json<AuthResponse>> {
    let email = body.email.trim().to_lowercase();
    let wrong = || AppError::Unauthorized("Email or password is incorrect".to_string());

    let row: Option<(Uuid, String, String, i16, bool)> = sqlx::query_as(
        "SELECT id, password_hash, purpose, completed_step, email_verified_at IS NOT NULL
         FROM users WHERE email = $1",
    )
    .bind(&email)
    .fetch_optional(&state.db)
    .await?;

    let Some((user_id, password_hash, purpose, completed_step, email_verified)) = row else {
        return Err(wrong());
    };

    let matches =
        password::verify_password(body.password, password_hash, &state.hashing_permits).await?;
    if !matches {
        return Err(wrong());
    }

    let purpose = Purpose::from_db(&purpose)
        .ok_or_else(|| AppError::Internal(format!("Unknown purpose in database: {purpose}")))?;

    Ok(Json(AuthResponse {
        token: jwt::create_token(user_id, &state.config)?,
        user_id,
        email,
        progress: Progress::new(purpose, completed_step, email_verified),
    }))
}
