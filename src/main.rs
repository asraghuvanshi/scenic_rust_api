//! Entry point of the Scenic API server.
//!
//! The startup sequence is:
//! 1. Load environment variables from `.env`.
//! 2. Set up logging.
//! 3. Read configuration.
//! 4. Create the database connection pool.
//! 5. Run database migrations (create or update tables).
//! 6. Build the router and start listening for HTTP requests.

// Each `mod` line tells the compiler to include a module.
// `mod config;` loads `src/config.rs`; `mod handlers;` loads `src/handlers/mod.rs`.
mod config;
mod error;
mod extractors;
mod handlers;
mod models;
mod routes;
mod state;
mod utils;

use std::time::Duration;

use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

use crate::config::Config;
use crate::state::AppState;

// `#[tokio::main]` turns `main` into an async function by starting the Tokio
// runtime first. Without it, Rust does not allow `async fn main`.
#[tokio::main]
async fn main() {
    // Read the `.env` file if it exists.
    // - File missing: fine, the server can also run with real environment
    //   variables (for example in Docker or on a cloud host).
    // - File present but broken (a line that is not KEY=VALUE): stop with a
    //   clear message. Otherwise none of its variables load, and the real
    //   cause is hidden behind a confusing "DATABASE_URL must be set" error.
    if let Err(err) = dotenvy::dotenv() {
        if !err.not_found() {
            panic!("Could not read the .env file: {err}");
        }
    }

    // Configure logging. The level comes from the RUST_LOG variable; if it is
    // not set we fall back to a sensible default.
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("scenic_api=debug,tower_http=info")),
        )
        .init();

    // Read all settings once at startup. If a required variable is missing the
    // program stops here with a clear message, instead of failing later.
    let config = Config::from_env();

    // Create a pool of database connections that handlers share.
    //
    // `connect_lazy` does not open a connection right away; it connects on the
    // first query. Migrations below need the database, so startup still
    // requires PostgreSQL. If it goes down later, the server keeps running
    // and /health reports the database as unavailable.
    let db = PgPoolOptions::new()
        .max_connections(config.db_max_connections)
        // How long a query waits for a free connection before giving up.
        .acquire_timeout(Duration::from_secs(3))
        .connect_lazy(&config.database_url)
        .expect("DATABASE_URL is not a valid PostgreSQL connection string");

    // Create or update the tables by running the SQL files in /migrations.
    // sqlx records which files already ran (in the `_sqlx_migrations` table),
    // so each file runs only once, in filename order.
    // Rule: never edit a migration that has already run. Add a new file instead.
    sqlx::migrate!("./migrations")
        .run(&db)
        .await
        .expect("Failed to run database migrations (is PostgreSQL running?)");

    // Bundle everything handlers need into one shared state value.
    let address = config.address();
    let state = AppState::new(db, config);

    // Build the router with all routes and middleware.
    let app = routes::create_router(state);

    // Bind the TCP port. This fails if another program is already using it.
    let listener = TcpListener::bind(&address)
        .await
        .unwrap_or_else(|err| panic!("Could not bind to {address}: {err}"));

    tracing::info!("Server running on http://{address}");

    // Serve requests until the process receives Ctrl+C (or SIGTERM on Unix).
    // Graceful shutdown lets requests that are in progress finish first.
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("Server error");

    tracing::info!("Server stopped");
}

/// Waits until the process is asked to stop.
///
/// Ctrl+C sends SIGINT in a terminal. Hosting platforms and Docker send
/// SIGTERM. We listen for both and return as soon as either arrives.
async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("Failed to listen for Ctrl+C");
    };

    // SIGTERM exists only on Unix-like systems (macOS, Linux).
    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("Failed to listen for SIGTERM")
            .recv()
            .await;
    };

    // On Windows there is no SIGTERM, so this future simply never completes.
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    // `select!` waits for whichever future finishes first.
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("Shutdown signal received, finishing open requests");
}
