mod config;
mod error;
mod extractors;
mod handlers;
mod models;
mod routes;
mod services;
mod state;
mod utils;

use std::time::Duration;

use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::state::AppState;

#[tokio::main]
async fn main() {
    // A missing .env is fine (Docker/cloud set real env vars). A broken one
    // must stop startup: otherwise none of its variables load and the error
    // shows up later as a misleading "DATABASE_URL must be set".
    if let Err(err) = dotenvy::dotenv() {
        if !err.not_found() {
            panic!("Could not read the .env file: {err}");
        }
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("scenic_api=debug,tower_http=info")),
        )
        .init();

    let config = Config::from_env();

    // Lazy: if the database goes down later the server keeps running and
    // /health reports it. Startup still needs it, for the migrations below.
    let db = PgPoolOptions::new()
        .max_connections(config.db_max_connections)
        .acquire_timeout(Duration::from_secs(3))
        .connect_lazy(&config.database_url)
        .expect("DATABASE_URL is not a valid PostgreSQL connection string");

    // Never edit a migration that has already run: sqlx checks their
    // checksums. Add a new file instead.
    sqlx::migrate!("./migrations")
        .run(&db)
        .await
        .expect("Failed to run database migrations (is PostgreSQL running?)");

    let address = config.address();
    let app = routes::create_router(AppState::new(db, config));

    let listener = TcpListener::bind(&address)
        .await
        .unwrap_or_else(|err| panic!("Could not bind to {address}: {err}"));

    tracing::info!("Server running on http://{address}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("Server error");

    tracing::info!("Server stopped");
}

/// Ctrl+C locally, SIGTERM from Docker and hosting platforms. Requests in
/// progress are allowed to finish.
async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("Failed to listen for Ctrl+C");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("Failed to listen for SIGTERM")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("Shutdown signal received, finishing open requests");
}
