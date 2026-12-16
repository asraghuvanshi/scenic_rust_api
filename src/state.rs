use std::sync::Arc;
use std::time::Instant;

use sqlx::PgPool;
use tokio::sync::Semaphore;

use crate::config::Config;
use crate::services::mailer::Mailer;

/// Cloned for every request, so every field must be cheap to clone.
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<Config>,
    pub started_at: Instant,
    /// Caps concurrent password hashing at half the CPU cores. Load test on
    /// 8 cores: with one hash per core, /health went from 2 ms to ~350 ms
    /// during a signup burst; with half the cores it stays fast.
    pub hashing_permits: Arc<Semaphore>,
    pub mailer: Mailer,
}

impl AppState {
    pub fn new(db: PgPool, config: Config) -> Self {
        let cpu_cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let hashing_slots = (cpu_cores / 2).max(1);

        Self {
            db,
            mailer: Mailer::from_config(&config),
            config: Arc::new(config),
            started_at: Instant::now(),
            hashing_permits: Arc::new(Semaphore::new(hashing_slots)),
        }
    }
}
