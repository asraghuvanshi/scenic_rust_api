use std::env;

#[derive(Clone, Debug)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub db_max_connections: u32,
    pub jwt_secret: String,
    pub jwt_valid_days: i64,
    pub resend_api_key: Option<String>,
    pub email_from: String,
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            host: env::var("APP_HOST").unwrap_or_else(|_| "0.0.0.0".to_string()),
            port: parse_or_default("APP_PORT", 8080),
            database_url: env::var("DATABASE_URL")
                .expect("DATABASE_URL must be set (see .env.example)"),
            db_max_connections: parse_or_default("DB_MAX_CONNECTIONS", 5),
            jwt_secret: read_jwt_secret(),
            jwt_valid_days: parse_or_default("JWT_VALID_DAYS", 30),
            resend_api_key: env::var("RESEND_API_KEY").ok().filter(|key| !key.trim().is_empty()),
            email_from: env::var("EMAIL_FROM")
                .unwrap_or_else(|_| "Scenic <onboarding@resend.dev>".to_string()),
        }
    }

    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

fn parse_or_default<T: std::str::FromStr>(name: &str, default: T) -> T {
    match env::var(name) {
        Ok(value) => value
            .parse()
            .unwrap_or_else(|_| panic!("{name} has an invalid value: {value}")),
        Err(_) => default,
    }
}

fn read_jwt_secret() -> String {
    let secret = env::var("JWT_SECRET")
        .expect("JWT_SECRET must be set (a random text of at least 32 characters)");
    if secret.len() < 32 {
        panic!("JWT_SECRET must be at least 32 characters long");
    }
    secret
}
