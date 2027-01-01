use crate::error::AppError;

pub const MAX_SHORT_TEXT_LEN: usize = 100;
pub const MAX_ABOUT_LEN: usize = 1000;
pub const MIN_HEIGHT_CM: i16 = 120;
pub const MAX_HEIGHT_CM: i16 = 230;
pub const MAX_INCOME_LPA: i32 = 10_000;

pub fn require_text(field: &str, value: &str) -> Result<(), AppError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(AppError::validation(format!("{field} is required")));
    }
    check_max_len(field, value, MAX_SHORT_TEXT_LEN)
}

pub fn optional_text(field: &str, value: &Option<String>, max_len: usize) -> Result<(), AppError> {
    match value {
        Some(text) => check_max_len(field, text.trim(), max_len),
        None => Ok(()),
    }
}

fn check_max_len(field: &str, value: &str, max_len: usize) -> Result<(), AppError> {
    if value.chars().count() > max_len {
        return Err(AppError::validation(format!("{field} must be at most {max_len} characters")));
    }
    Ok(())
}

pub fn check_height(height_cm: i16) -> Result<(), AppError> {
    if !(MIN_HEIGHT_CM..=MAX_HEIGHT_CM).contains(&height_cm) {
        return Err(AppError::validation(format!(
            "height_cm must be between {MIN_HEIGHT_CM} and {MAX_HEIGHT_CM}"
        )));
    }
    Ok(())
}

pub fn clean_optional(value: &Option<String>) -> Option<&str> {
    match value {
        Some(text) if !text.trim().is_empty() => Some(text.trim()),
        _ => None,
    }
}
