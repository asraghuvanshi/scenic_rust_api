//! Login tokens (JWT), sent by the app as `Authorization: Bearer <token>`.

use chrono::{Duration, Utc};
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::config::Config;
use crate::error::AppError;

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
        exp: (now + Duration::days(config.jwt_valid_days)).timestamp(),
    };
    let key = EncodingKey::from_secret(config.jwt_secret.as_bytes())
        .map_err(|err| AppError::Internal(format!("Invalid JWT secret: {err}")))?;

    encode(&Header::default(), &claims, &key)
        .map_err(|err| AppError::Internal(format!("Could not create token: {err}")))
}

/// Returns the user ID if the signature is valid and the token has not expired.
pub fn verify_token(token: &str, config: &Config) -> Result<Uuid, AppError> {
    let key = DecodingKey::from_secret(config.jwt_secret.as_bytes())
        .map_err(|err| AppError::Internal(format!("Invalid JWT secret: {err}")))?;

    decode::<Claims>(token, &key, &Validation::default())
        .map(|data| data.claims.sub)
        .map_err(|_| AppError::Unauthorized("Your session is invalid or has expired, please log in again".to_string()))
}
