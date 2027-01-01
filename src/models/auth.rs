use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::onboarding::Progress;
use crate::services::session::Tokens;

const MIN_PASSWORD_LEN: usize = 8;
const MAX_PASSWORD_LEN: usize = 128;
const MAX_EMAIL_LEN: usize = 254;

#[derive(Debug, Deserialize)]
pub struct SignupRequest {
    pub email: String,
    pub phone: String,
    pub password: String,
    pub accept_terms: bool,
}

impl SignupRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        let email = self.email.trim();
        if email.len() < 3 || email.len() > MAX_EMAIL_LEN || !email.contains('@') || email.contains(' ') {
            return Err(AppError::validation("Please enter a valid email address"));
        }

        if normalize_phone(&self.phone).is_none() {
            return Err(AppError::validation(
                "Please enter a valid mobile number with country code, e.g. +919876543210",
            ));
        }

        check_password(&self.password)?;

        if !self.accept_terms {
            return Err(AppError::validation("Please accept the terms and confirm you are 18 or older"));
        }
        Ok(())
    }
}

pub fn normalize_phone(phone: &str) -> Option<String> {
    let cleaned: String = phone.chars().filter(|c| !matches!(c, ' ' | '-')).collect();
    let digits = cleaned.strip_prefix('+')?;
    let valid = (8..=15).contains(&digits.len())
        && digits.chars().all(|c| c.is_ascii_digit())
        && !digits.starts_with('0');
    valid.then_some(cleaned)
}

pub fn check_password(password: &str) -> Result<(), AppError> {
    let len = password.chars().count();
    if len < MIN_PASSWORD_LEN {
        return Err(AppError::validation(format!("Password must be at least {MIN_PASSWORD_LEN} characters")));
    }
    if len > MAX_PASSWORD_LEN {
        return Err(AppError::validation(format!("Password must be at most {MAX_PASSWORD_LEN} characters")));
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct AuthResponse {
    #[serde(flatten)]
    pub tokens: Tokens,
    pub user_id: Uuid,
    pub email: String,
    pub progress: Progress,
}

#[derive(Debug, Serialize)]
pub struct MeResponse {
    pub user_id: Uuid,
    pub email: String,
    pub progress: Progress,
}

#[derive(Debug, Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
}
