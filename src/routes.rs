//! The list of all URLs the API answers, and the middleware around them.
//!
//! Keeping every route in one file gives a single place to see the whole API.

use std::time::Duration;

use axum::{
    Router,
    extract::DefaultBodyLimit,
    http::StatusCode,
    routing::{get, post},
};
use tower_http::{cors::CorsLayer, timeout::TimeoutLayer, trace::TraceLayer};

use crate::error::AppError;
use crate::handlers::{auth, health};
use crate::state::AppState;

/// Largest request body accepted, in bytes.
///
/// A signup body is about 1 KB, so 64 KB leaves plenty of room. Rejecting
/// bigger bodies early stops anyone from making the server read megabytes of
/// junk. Photo uploads will get their own, larger limit on their own route.
const MAX_BODY_BYTES: usize = 64 * 1024;

/// Longest time a request may take before the server gives up and answers
/// `408 Request Timeout`. Stops slow or stuck requests from piling up.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);

/// Builds the application router.
pub fn create_router(state: AppState) -> Router {
    // Every route here is served under /api (see `nest` below).
    // So "/auth/signup" is reached at POST /api/auth/signup.
    let api_routes = Router::new().route("/auth/signup", post(auth::signup));

    Router::new()
        // Health check stays outside /api so load balancers and monitoring
        // tools can call it at a fixed, simple path.
        .route("/health", get(health::health_check))
        // `nest` puts every route of `api_routes` under the /api prefix.
        .nest("/api", api_routes)
        // Any URL not listed above gets a JSON 404, matching our error format.
        .fallback(not_found)
        // Middleware is applied to every route registered above.
        //
        // Layers wrap each other like an onion: the one added LAST is the
        // OUTERMOST and sees the request first. Here a request passes through
        // CORS, then logging, then the timeout, then the body limit, and only
        // then reaches the handler.
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            REQUEST_TIMEOUT,
        ))
        // TraceLayer logs each request: method, path, status and duration.
        .layer(TraceLayer::new_for_http())
        // CorsLayer lets browsers on other domains call the API.
        // `permissive` allows everything, which is fine for development.
        // Restrict it to your frontend's domain before going to production.
        .layer(CorsLayer::permissive())
        // Make AppState available to handlers through `State<AppState>`.
        .with_state(state)
}

/// Answer for URLs that do not exist.
async fn not_found() -> AppError {
    AppError::NotFound("This endpoint does not exist".to_string())
}
