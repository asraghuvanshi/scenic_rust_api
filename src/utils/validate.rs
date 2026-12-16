//! Field checks shared by the signup steps.

use crate::error::AppError;

/// Caps names, city, job title etc. so one request cannot store megabytes of text.
pub const MAX_SHORT_TEXT_LEN: usize = 100;
pub const MAX_BIO_LEN: usize = 500;
pub const MIN_HEIGHT_CM: i16 = 120;
pub const MAX_HEIGHT_CM: i16 = 230;
/// 10,000 LPA = 100 crore per year. Anything above is surely a typo.
pub const MAX_INCOME_LPA: i32 = 10_000;

pub fn bad_request(message: impl Into<String>) -> AppError {
    AppError::BadRequest(message.into())
}

pub fn require_text(field: &str, value: &str) -> Result<(), AppError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(bad_request(format!("{field} is required")));
    }
    check_max_len(field, value, MAX_SHORT_TEXT_LEN)
}

pub fn optional_text(field: &str, value: &Option<String>, max_len: usize) -> Result<(), AppError> {
    match value {
        Some(text) => check_max_len(field, text.trim(), max_len),
        None => Ok(()),
    }
}

/// Counts characters, not bytes: Hindi letters take several bytes each.
fn check_max_len(field: &str, value: &str, max_len: usize) -> Result<(), AppError> {
    if value.chars().count() > max_len {
        return Err(bad_request(format!("{field} must be at most {max_len} characters")));
    }
    Ok(())
}

pub fn check_height(height_cm: i16) -> Result<(), AppError> {
    if !(MIN_HEIGHT_CM..=MAX_HEIGHT_CM).contains(&height_cm) {
        return Err(bad_request(format!(
            "height_cm must be between {MIN_HEIGHT_CM} and {MAX_HEIGHT_CM}"
        )));
    }
    Ok(())
}

/// Stores NULL instead of "" for blank optional fields.
pub fn clean_optional(value: &Option<String>) -> Option<&str> {
    match value {
        Some(text) if !text.trim().is_empty() => Some(text.trim()),
        _ => None,
    }
}
