use chrono::{Duration, Utc};
use jsonwebtoken::{
    DecodingKey, EncodingKey, Header, Validation, decode, encode, errors::ErrorKind,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::config::Config;
use crate::error::{AppError, ErrorCode};

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    sub: Uuid,
    iat: i64,
    exp: i64,
}

pub fn create_token(user_id: Uuid, config: &Config) -> Result<String, AppError> {
    let now = Utc::now();
    let claims = Claims {
        sub: user_id,
        iat: now.timestamp(),
        exp: (now + Duration::minutes(config.access_token_minutes)).timestamp(),
    };
    let key = EncodingKey::from_secret(config.jwt_secret.as_bytes())
        .map_err(|err| AppError::internal(format!("Invalid JWT secret: {err}")))?;

    encode(&Header::default(), &claims, &key)
        .map_err(|err| AppError::internal(format!("Could not create token: {err}")))
}

pub fn verify_token(token: &str, config: &Config) -> Result<Uuid, AppError> {
    let key = DecodingKey::from_secret(config.jwt_secret.as_bytes())
        .map_err(|err| AppError::internal(format!("Invalid JWT secret: {err}")))?;

    decode::<Claims>(token, &key, &Validation::default())
        .map(|data| data.claims.sub)
        .map_err(|err| match err.kind() {
            ErrorKind::ExpiredSignature => {
                AppError::new(ErrorCode::TokenExpired, "Access token has expired")
            }
            _ => AppError::new(ErrorCode::TokenInvalid, "Your session is invalid, please log in again"),
        })
}
