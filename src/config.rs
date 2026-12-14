//! Application configuration.
//!

use std::env;

/// Settings the server
#[derive(Clone, Debug)]
pub struct Config {
    pub host: String,
    /// TCP port to listen on.
    pub port: u16,
    /// PostgreSQL connection string.
    pub database_url: String,
    /// Maximum number of open database connections in the pool.
    pub db_max_connections: u32,
}

impl Config {
    /// Builds the config from environment variables.
    ///
    /// Optional settings fall back to defaults. Required ones stop the program
    /// with a clear message, because the server cannot work without them.
    pub fn from_env() -> Self {
        Self {
            host: env::var("APP_HOST").unwrap_or_else(|_| "0.0.0.0".to_string()),
            port: parse_or_default("APP_PORT", 8080),
            database_url: env::var("DATABASE_URL")
                .expect("DATABASE_URL must be set (see .env.example)"),
            db_max_connections: parse_or_default("DB_MAX_CONNECTIONS", 5),
        }
    }

    /// Returns the address to bind, for example `0.0.0.0:8080`.
    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

/// Reads an environment variable and converts it to a number (or any type that
/// can be parsed from text)

fn parse_or_default<T: std::str::FromStr>(name: &str, default: T) -> T {
    match env::var(name) {
        Ok(value) => value
            .parse()
            .unwrap_or_else(|_| panic!("{name} has an invalid value: {value}")),
        Err(_) => default,
    }
}
