use axum::extract::State;
use serde::Serialize;
use serde_json::json;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::response::ApiResponse;
use crate::state::AppState;

#[derive(Serialize)]
pub struct HealthResponse {
    version: &'static str,
    uptime_seconds: u64,
    database: &'static str,
}

pub async fn health_check(State(state): State<AppState>) -> AppResult<ApiResponse<HealthResponse>> {
    let database_ok = sqlx::query("SELECT 1")
        .execute(&state.db)
        .await
        .is_ok();

    let mut body = HealthResponse {
        version: env!("CARGO_PKG_VERSION"),
        uptime_seconds: state.started_at.elapsed().as_secs(),
        database: "up",
    };

    if !database_ok {
        tracing::warn!("Health check: database is not reachable");
        body.database = "down";
        return Err(AppError::new(ErrorCode::ServiceUnavailable, "Database is not reachable")
            .with_data(json!(body)));
    }

    Ok(ApiResponse::ok("Service is healthy", body))
}
