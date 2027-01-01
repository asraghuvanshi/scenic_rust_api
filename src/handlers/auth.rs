use axum::extract::State;
use uuid::Uuid;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::extractors::{AppJson, AuthUser, ClientIp};
use crate::handlers::onboarding::load_account;
use crate::models::auth::{
    AuthResponse, LoginRequest, MeResponse, RefreshRequest, SignupRequest, normalize_phone,
};
use crate::models::onboarding::{Progress, STEP_ACCOUNT};
use crate::response::ApiResponse;
use crate::services::otp::{self, Purpose};
use crate::services::session;
use crate::state::AppState;
use crate::utils::password;

pub async fn signup(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    AppJson(body): AppJson<SignupRequest>,
) -> AppResult<ApiResponse<AuthResponse>> {
    body.validate()?;

    let email = body.email.trim().to_lowercase();
    let phone = normalize_phone(&body.phone)
        .ok_or_else(|| AppError::validation("Please enter a valid mobile number"))?;

    state.rate_limiter.signup(ip)?;

    let password_hash =
        password::hash_password(body.password.clone(), &state.hashing_permits).await?;

    let user_id = Uuid::new_v4();

    let insert = sqlx::query(
        "INSERT INTO users
            (id, email, phone, password_hash, status, completed_step, terms_accepted_at)
         VALUES ($1, $2, $3, $4, 'onboarding', $5, NOW())",
    )
    .bind(user_id)
    .bind(&email)
    .bind(&phone)
    .bind(&password_hash)
    .bind(STEP_ACCOUNT)
    .execute(&state.db)
    .await;

    if let Err(err) = insert {
        if let Some(db_err) = err.as_database_error() {
            if db_err.is_unique_violation() {
                return Err(match db_err.constraint() {
                    Some("users_phone_key") => AppError::new(
                        ErrorCode::PhoneTaken,
                        "An account with this phone number already exists",
                    ),
                    _ => AppError::new(
                        ErrorCode::EmailTaken,
                        "An account with this email already exists",
                    ),
                });
            }
        }
        return Err(err.into());
    }

    tracing::info!(%user_id, "New account created");

    let message = match otp::send_code(&state, user_id, &email, Purpose::VerifyEmail).await {
        Ok(_) => "Account created. We sent a verification code to your email",
        Err(err) => {
            tracing::warn!(%user_id, "Signup OTP email not sent: {err:?}");
            "Account created, but we could not send the code. Please tap resend"
        }
    };

    let mut conn = state.db.acquire().await?;
    let data = AuthResponse {
        tokens: session::start(&state, &mut conn, user_id).await?,
        user_id,
        email,
        progress: Progress::new(STEP_ACCOUNT, false),
    };
    Ok(ApiResponse::created(message, data))
}

pub async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    AppJson(body): AppJson<LoginRequest>,
) -> AppResult<ApiResponse<AuthResponse>> {
    let email = body.email.trim().to_lowercase();
    let attempt = state.rate_limiter.login(&email, ip)?;
    let wrong = || AppError::new(ErrorCode::InvalidCredentials, "Email or password is incorrect");

    let row: Option<(Uuid, String, i16, bool)> = sqlx::query_as(
        "SELECT id, password_hash, completed_step, email_verified_at IS NOT NULL
         FROM users WHERE email = $1",
    )
    .bind(&email)
    .fetch_optional(&state.db)
    .await?;

    let Some((user_id, password_hash, completed_step, email_verified)) = row else {
        return Err(wrong());
    };

    let matches =
        password::verify_password(body.password, password_hash, &state.hashing_permits).await?;
    if !matches {
        return Err(wrong());
    }
    attempt.succeeded();

    let mut conn = state.db.acquire().await?;
    let data = AuthResponse {
        tokens: session::start(&state, &mut conn, user_id).await?,
        user_id,
        email,
        progress: Progress::new(completed_step, email_verified),
    };
    Ok(ApiResponse::ok("Logged in successfully", data))
}

pub async fn refresh(
    State(state): State<AppState>,
    AppJson(body): AppJson<RefreshRequest>,
) -> AppResult<ApiResponse<session::Tokens>> {
    let (_, tokens) = session::refresh(&state, &body.refresh_token).await?;
    Ok(ApiResponse::ok("Session refreshed", tokens))
}

pub async fn logout(
    State(state): State<AppState>,
    AppJson(body): AppJson<RefreshRequest>,
) -> AppResult<ApiResponse<()>> {
    session::end(&state, &body.refresh_token).await?;
    Ok(ApiResponse::ok("Logged out", ()))
}

/// Who is logged in and where signup stands; the app calls it on launch.
pub async fn me(State(state): State<AppState>, user: AuthUser) -> AppResult<ApiResponse<MeResponse>> {
    let mut conn = state.db.acquire().await?;
    let account = load_account(&mut conn, user.user_id).await?;
    Ok(ApiResponse::ok(
        "OK",
        MeResponse {
            user_id: user.user_id,
            email: account.email,
            progress: Progress::new(account.completed_step, account.email_verified),
        },
    ))
}
