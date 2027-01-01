use std::env;

#[derive(Clone, Debug)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub db_max_connections: u32,
    pub jwt_secret: String,
    pub access_token_minutes: i64,
    pub refresh_token_days: i64,
    pub resend_api_key: Option<String>,
    pub email_from: String,
    pub storage: StorageConfig,
    /// Take the caller's address from `X-Forwarded-For`. Only for a server
    /// reachable solely through a proxy: anyone else could fake the header.
    pub trust_proxy: bool,
}

#[derive(Clone, Debug)]
pub enum StorageConfig {
    Local { upload_dir: String },
    R2(R2Config),
}

#[derive(Clone)]
pub struct R2Config {
    pub endpoint: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    pub public_bucket: String,
    pub private_bucket: String,
    /// Without a trailing slash.
    pub public_url: Option<String>,
}

/// Written by hand so the keys can never end up in a log.
impl std::fmt::Debug for R2Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("R2Config")
            .field("endpoint", &self.endpoint)
            .field("public_bucket", &self.public_bucket)
            .field("private_bucket", &self.private_bucket)
            .field("public_url", &self.public_url)
            .finish_non_exhaustive()
    }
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
            access_token_minutes: parse_or_default("ACCESS_TOKEN_MINUTES", 15),
            refresh_token_days: parse_or_default("REFRESH_TOKEN_DAYS", 30),
            resend_api_key: env::var("RESEND_API_KEY").ok().filter(|key| !key.trim().is_empty()),
            email_from: env::var("EMAIL_FROM")
                .unwrap_or_else(|_| "Scenic <onboarding@resend.dev>".to_string()),
            storage: read_storage(),
            trust_proxy: parse_or_default("TRUST_PROXY", false),
        }
    }

    pub fn address(&self) -> String {
        // IPv6 hosts such as "::" must be bracketed: "[::]:8080".
        if self.host.contains(':') && !self.host.starts_with('[') {
            format!("[{}]:{}", self.host, self.port)
        } else {
            format!("{}:{}", self.host, self.port)
        }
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

fn read_storage() -> StorageConfig {
    match non_empty("STORAGE").as_deref() {
        None | Some("local") => StorageConfig::Local {
            upload_dir: non_empty("UPLOAD_DIR").unwrap_or_else(|| "uploads".to_string()),
        },
        Some("r2") => StorageConfig::R2(R2Config {
            endpoint: non_empty("R2_ENDPOINT").unwrap_or_else(|| {
                format!("https://{}.r2.cloudflarestorage.com", required_for_r2("R2_ACCOUNT_ID"))
            }),
            access_key_id: required_for_r2("R2_ACCESS_KEY_ID"),
            secret_access_key: required_for_r2("R2_SECRET_ACCESS_KEY"),
            public_bucket: required_for_r2("R2_PUBLIC_BUCKET"),
            private_bucket: required_for_r2("R2_PRIVATE_BUCKET"),
            public_url: non_empty("R2_PUBLIC_URL")
                .map(|url| url.trim_end_matches('/').to_string()),
        }),
        Some(other) => panic!("STORAGE must be local or r2, not {other}"),
    }
}

fn non_empty(name: &str) -> Option<String> {
    env::var(name).ok().map(|value| value.trim().to_string()).filter(|value| !value.is_empty())
}

fn required_for_r2(name: &str) -> String {
    non_empty(name).unwrap_or_else(|| panic!("{name} must be set when STORAGE=r2"))
}

fn read_jwt_secret() -> String {
    let secret = env::var("JWT_SECRET")
        .expect("JWT_SECRET must be set (a random text of at least 32 characters)");
    if secret.len() < 32 {
        panic!("JWT_SECRET must be at least 32 characters long");
    }
    secret
}
