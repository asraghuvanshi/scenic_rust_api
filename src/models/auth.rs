//! Signup step 1 (create the account) and login.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::choices::{ProfileCreatedBy, Purpose};
use crate::models::onboarding::Progress;
use crate::utils::validate::bad_request;

const MIN_PASSWORD_LEN: usize = 8;
/// Hashing cost grows with length, so huge passwords could be used to burn CPU.
const MAX_PASSWORD_LEN: usize = 128;
/// RFC 5321 limit.
const MAX_EMAIL_LEN: usize = 254;

#[derive(Debug, Deserialize)]
pub struct SignupRequest {
    pub email: String,
    /// With country code, e.g. "+919876543210".
    pub phone: String,
    pub password: String,
    pub purpose: Purpose,
    /// Required for matrimony (parents often sign up for their children).
    /// Dating accounts are always "self".
    pub profile_created_by: Option<ProfileCreatedBy>,
    /// Agrees to the terms and confirms being 18+.
    pub accept_terms: bool,
}

impl SignupRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        let email = self.email.trim();
        if email.len() < 3 || email.len() > MAX_EMAIL_LEN || !email.contains('@') || email.contains(' ') {
            return Err(bad_request("Please enter a valid email address"));
        }

        if normalize_phone(&self.phone).is_none() {
            return Err(bad_request(
                "Please enter a valid mobile number with country code, e.g. +919876543210",
            ));
        }

        check_password(&self.password)?;

        if !self.accept_terms {
            return Err(bad_request("Please accept the terms and confirm you are 18 or older"));
        }

        match (self.purpose, self.profile_created_by) {
            (Purpose::Matrimony, None) => Err(bad_request(
                "profile_created_by is required for matrimony",
            )),
            (Purpose::Dating, Some(by)) if by != ProfileCreatedBy::Myself => Err(bad_request(
                "A dating profile can only be created by the person themselves",
            )),
            _ => Ok(()),
        }
    }

    pub fn created_by(&self) -> ProfileCreatedBy {
        self.profile_created_by.unwrap_or(ProfileCreatedBy::Myself)
    }
}

/// "+91 98765-43210" -> "+919876543210". `None` unless it is valid E.164.
pub fn normalize_phone(phone: &str) -> Option<String> {
    let cleaned: String = phone.chars().filter(|c| !matches!(c, ' ' | '-')).collect();
    let digits = cleaned.strip_prefix('+')?;
    let valid = (8..=15).contains(&digits.len())
        && digits.chars().all(|c| c.is_ascii_digit())
        && !digits.starts_with('0');
    valid.then_some(cleaned)
}

fn check_password(password: &str) -> Result<(), AppError> {
    let len = password.chars().count();
    if len < MIN_PASSWORD_LEN {
        return Err(bad_request(format!("Password must be at least {MIN_PASSWORD_LEN} characters")));
    }
    if len > MAX_PASSWORD_LEN {
        return Err(bad_request(format!("Password must be at most {MAX_PASSWORD_LEN} characters")));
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
    pub token: String,
    pub user_id: Uuid,
    pub email: String,
    /// Tells the app which signup screen to show.
    pub progress: Progress,
}
