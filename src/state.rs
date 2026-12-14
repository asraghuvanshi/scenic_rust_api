//! Shared application state.
//!
//! Anything that many handlers need (the database pool, the config, and later
//! things like a Redis client) lives here. Axum hands a copy to every handler
//! that asks for it with the `State(...)` extractor.

use std::sync::Arc;
use std::time::Instant;

use sqlx::PgPool;
use tokio::sync::Semaphore;

use crate::config::Config;

/// Data available to every request handler.
///
/// Axum clones the state for each request, so cloning must be cheap:
/// - `PgPool` is already a cheap handle to a shared pool.
/// - `Arc<...>` shares one value instead of copying it each time.
#[derive(Clone)]
pub struct AppState {
    /// Pool of PostgreSQL connections.
    pub db: PgPool,
    /// Settings loaded at startup.
    /// No handler reads it yet; upcoming features (for example JWT auth) will.
    /// `allow(dead_code)` silences the "never read" warning until then.
    #[allow(dead_code)]
    pub config: Arc<Config>,
    /// Moment the server started. Used to report uptime in /health.
    pub started_at: Instant,
    /// Limits how many passwords are hashed at the same time.
    ///
    /// A semaphore holds a fixed number of "permits". A task takes a permit
    /// before hashing and gives it back when done; if none are free, it waits.
    /// Hashing is heavy CPU work, so we allow it on half of the CPU cores.
    /// The other half stays free for every other request. Load test on an
    /// 8-core machine: with one hash per core, /health slowed from 2 ms to
    /// about 350 ms during a burst of signups; with half the cores it stays fast.
    pub hashing_permits: Arc<Semaphore>,
}

impl AppState {
    pub fn new(db: PgPool, config: Config) -> Self {
        // Number of CPU cores the program may use. Falls back to 4 if the
        // system cannot tell us.
        let cpu_cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);

        // Half the cores, but at least 1 so hashing can always run.
        let hashing_slots = (cpu_cores / 2).max(1);

        Self {
            db,
            config: Arc::new(config),
            started_at: Instant::now(),
            hashing_permits: Arc::new(Semaphore::new(hashing_slots)),
        }
    }
}
