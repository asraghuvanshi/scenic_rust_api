//! Account endpoints: signup now, login later.

use axum::{Json, extract::State, http::StatusCode};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::extractors::AppJson;
use crate::models::signup::{Purpose, SignupRequest, SignupResponse};
use crate::state::AppState;
use crate::utils::password;

/// `POST /api/auth/signup`
///
/// Creates the account, the common profile, and the dating or matrimony
/// details, all in one database transaction.
///
/// Responses:
/// - `201 Created`: account created.
/// - `400 Bad Request`: a rule failed (short password, under age, ...).
/// - `409 Conflict`: the email is already registered.
/// - `422 Unprocessable Entity`: the JSON is missing fields or has an unknown
///   choice (sent by the `AppJson` extractor before this function runs).
///
/// The body is read with `AppJson` instead of `Json` so that JSON errors use
/// the same `{ "error": "..." }` format as every other error.
pub async fn signup(
    State(state): State<AppState>,
    AppJson(body): AppJson<SignupRequest>,
) -> AppResult<(StatusCode, Json<SignupResponse>)> {
    //  Check business rules. `?` returns the 400 error right away if one fails.
    body.validate()?;

    //  Clean the email so the same address always matches one account.
    let email = body.email.trim().to_lowercase();

    //  Hash the password. Only the hash goes into the database.
    //    `hashing_permits` caps how many hashes run at once (see AppState).
    let password_hash =
        password::hash_password(body.password.clone(), &state.hashing_permits).await?;

    //  Generate the new user's ID in Rust, so we know it before inserting.
    let user_id = Uuid::new_v4();

    //  Start a transaction: either all the inserts below are saved, or none
    //    are. Without it, a failure halfway would leave a user with no profile.
    //    If we return early with an error, the transaction is dropped and
    //    PostgreSQL rolls it back automatically.
    let mut tx = state.db.begin().await?;

    //  Insert the account. `$1, $2, ...` are placeholders filled by `.bind()`
    //    in order. Never build SQL by pasting user input into the string:
    //    placeholders prevent SQL injection.
    let insert_user = sqlx::query(
        "INSERT INTO users (id, email, password_hash, purpose)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(user_id)
    .bind(&email)
    .bind(&password_hash)
    .bind(body.purpose.as_str())
    // `&mut *tx` runs the query inside the transaction.
    .execute(&mut *tx)
    .await;

    // The UNIQUE constraint on users.email rejects duplicates. We turn that
    // specific database error into a friendly 409 instead of a 500.
    if let Err(err) = insert_user {
        if is_unique_violation(&err) {
            return Err(AppError::Conflict(
                "An account with this email already exists".to_string(),
            ));
        }
        return Err(err.into());
    }

    //  Insert the common profile.
    sqlx::query(
        "INSERT INTO profiles
            (user_id, full_name, gender, date_of_birth, city, job_title, company_name, industry)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(user_id)
    .bind(body.full_name.trim())
    .bind(body.gender.as_str())
    .bind(body.date_of_birth)
    .bind(body.city.trim())
    .bind(body.job_title.trim())
    .bind(clean_optional(&body.company_name))
    .bind(body.industry.trim())
    .execute(&mut *tx)
    .await?;

    //  Insert the purpose-specific details. `match` makes us handle both
    //    cases; adding a third purpose later would not compile until handled.
    match &body.purpose {
        Purpose::Dating(details) => {
            sqlx::query(
                "INSERT INTO dating_details
                    (user_id, interested_in, relationship_goal, height_cm, bio)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(user_id)
            .bind(details.interested_in.as_str())
            .bind(details.relationship_goal.as_str())
            .bind(details.height_cm)
            .bind(clean_optional(&details.bio))
            .execute(&mut *tx)
            .await?;
        }
        Purpose::Matrimony(details) => {
            sqlx::query(
                "INSERT INTO matrimony_details
                    (user_id, religion, community, mother_tongue, marital_status,
                     height_cm, education, annual_income_lpa, profile_created_by)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(user_id)
            .bind(details.religion.trim())
            .bind(clean_optional(&details.community))
            .bind(details.mother_tongue.trim())
            .bind(details.marital_status.as_str())
            .bind(details.height_cm)
            .bind(details.education.trim())
            .bind(details.annual_income_lpa)
            .bind(details.profile_created_by.as_str())
            .execute(&mut *tx)
            .await?;
        }
    }

    // Save everything.
    tx.commit().await?;

    tracing::info!(%user_id, purpose = body.purpose.as_str(), "New user signed up");

    //  Reply with 201 Created and the new account's basic info.
    let response = SignupResponse {
        user_id,
        email,
        purpose: body.purpose.as_str(),
        message: "Account created successfully",
    };
    Ok((StatusCode::CREATED, Json(response)))
}

/// True if the database refused the insert because of a UNIQUE constraint.
fn is_unique_violation(err: &sqlx::Error) -> bool {
    match err.as_database_error() {
        Some(db_err) => db_err.is_unique_violation(),
        None => false,
    }
}

/// Trims an optional text field and treats an empty string as "not provided",
/// so the database stores NULL instead of "".
fn clean_optional(value: &Option<String>) -> Option<&str> {
    match value {
        Some(text) if !text.trim().is_empty() => Some(text.trim()),
        _ => None,
    }
}
