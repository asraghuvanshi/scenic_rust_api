use std::sync::Arc;
use std::time::Instant;

use sqlx::PgPool;
use tokio::sync::Semaphore;

use crate::config::Config;
use crate::services::mailer::Mailer;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<Config>,
    pub started_at: Instant,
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
