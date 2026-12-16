use axum::{Json, extract::State, http::StatusCode};
use serde::Serialize;

use crate::state::AppState;

#[derive(Serialize)]
pub struct HealthResponse {
    /// "ok", or "degraded" when the database is down.
    status: &'static str,
    /// From Cargo.toml, to confirm which build is deployed.
    version: &'static str,
    uptime_seconds: u64,
    database: &'static str,
}

/// `GET /health`. Answers 503 when the database is down, so a load balancer
/// stops sending traffic to this instance until it recovers.
pub async fn health_check(State(state): State<AppState>) -> (StatusCode, Json<HealthResponse>) {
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
        version: env!("CARGO_PKG_VERSION"),
        uptime_seconds: state.started_at.elapsed().as_secs(),
        database,
    };

    (status_code, Json(body))
}
