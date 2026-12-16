use std::time::Duration;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    http::StatusCode,
    routing::{get, post, put},
};
use tower_http::{cors::CorsLayer, timeout::TimeoutLayer, trace::TraceLayer};

use crate::error::AppError;
use crate::handlers::{auth, email_verification, health, onboarding};
use crate::state::AppState;

/// A signup body is about 1 KB. Photo uploads will get their own, larger limit.
const MAX_BODY_BYTES: usize = 64 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

pub fn create_router(state: AppState) -> Router {
    let api_routes = Router::new()
        .route("/auth/signup", post(auth::signup))
        .route("/auth/login", post(auth::login))
        // Same route for the first send and for "resend code".
        .route("/auth/email/send-otp", post(email_verification::send_otp))
        .route("/auth/email/verify-otp", post(email_verification::verify_otp))
        .route("/signup/status", get(onboarding::status))
        .route("/signup/profile", put(onboarding::save_profile));

    Router::new()
        // Outside /api so load balancers can use a fixed, simple path.
        .route("/health", get(health::health_check))
        .nest("/api", api_routes)
        .fallback(not_found)
        // The last layer added is the outermost: requests pass through CORS,
        // logging, timeout, then the body limit.
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            REQUEST_TIMEOUT,
        ))
        .layer(TraceLayer::new_for_http())
        // TODO: restrict to the frontend's domain before production.
        .layer(CorsLayer::permissive())
        .with_state(state)
}

async fn not_found() -> AppError {
    AppError::NotFound("This endpoint does not exist".to_string())
}
