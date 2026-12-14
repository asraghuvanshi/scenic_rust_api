//! Health check endpoint.
//!
//! Monitoring tools, load balancers and deployment platforms call this URL to
//! find out whether the server is working and can be sent traffic.

use axum::{Json, extract::State, http::StatusCode};
use serde::Serialize;

use crate::state::AppState;

/// JSON body returned by `GET /health`.
///
/// `Serialize` lets serde convert this struct into JSON automatically.
/// Example:
/// ```json
/// { "status": "ok", "version": "0.1.0", "uptime_seconds": 42, "database": "up" }
/// ```
#[derive(Serialize)]
pub struct HealthResponse {
    /// "ok" when every dependency works, "degraded" when something is down.
    status: &'static str,
    /// Version from Cargo.toml, useful to confirm which build is deployed.
    version: &'static str,
    /// Seconds since the server started.
    uptime_seconds: u64,
    /// "up" if the database answered, "down" otherwise.
    database: &'static str,
}

/// `GET /health`
///
/// Checks the database with a tiny query and reports the result.
///
/// Returns:
/// - `200 OK` when the database answers.
/// - `503 Service Unavailable` when it does not, so a load balancer stops
///   sending traffic to this instance until it recovers.
///
/// The return type `(StatusCode, Json<HealthResponse>)` is a tuple; Axum turns
/// it into a response with that status code and a JSON body.
pub async fn health_check(State(state): State<AppState>) -> (StatusCode, Json<HealthResponse>) {
    // `SELECT 1` is the cheapest possible query: it only proves we can reach
    // the database and get an answer back.
    let database_ok = sqlx::query("SELECT 1")
        .execute(&state.db)
        .await
        .is_ok();

    let (status_code, status, database) = if database_ok {
        (StatusCode::OK, "ok", "up")
    } else {
        tracing::warn!("Health check: database is not reachable");
        (StatusCode::SERVICE_UNAVAILABLE, "degraded", "down")
    };

    let body = HealthResponse {
        status,
        // `env!` reads a value at compile time. Cargo sets CARGO_PKG_VERSION
        // from the `version` field in Cargo.toml.
        version: env!("CARGO_PKG_VERSION"),
        uptime_seconds: state.started_at.elapsed().as_secs(),
        database,
    };

    (status_code, Json(body))
}
