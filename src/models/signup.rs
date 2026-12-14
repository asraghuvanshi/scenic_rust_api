//! Request and response shapes for `POST /api/auth/signup`.
//!
//! The user picks a purpose, dating or matrimony, and sends the details for
//! that purpose. Example for dating:
//!
//! ```json
//! {
//!   "email": "amit@example.com",
//!   "password": "secret123",
//!   "full_name": "Amit Singh",
//!   "gender": "male",
//!   "date_of_birth": "1995-06-20",
//!   "city": "Bangalore",
//!   "job_title": "iOS Developer",
//!   "company_name": "Acme",
//!   "industry": "Software",
//!   "purpose": "dating",
//!   "details": {
//!     "interested_in": "women",
//!     "relationship_goal": "serious_relationship",
//!     "height_cm": 175,
//!     "bio": "Coffee, code and weekend treks."
//!   }
//! }
//! ```
//!
//! For matrimony, `"purpose": "matrimony"` and `details` holds the matrimony
//! fields instead (see `MatrimonyDetails`).

use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;

// ---------------------------------------------------------------------------
// Request
// ---------------------------------------------------------------------------

/// Body of the signup request.
///
/// `Deserialize` lets serde build this struct from JSON. If a required field is
/// missing or has the wrong type, Axum rejects the request before our handler
/// runs.
#[derive(Debug, Deserialize)]
pub struct SignupRequest {
    // Account
    pub email: String,
    pub password: String,

    // Common profile fields, needed for both dating and matrimony
    pub full_name: String,
    pub gender: Gender,
    /// Format: "YYYY-MM-DD". chrono parses it into a real date.
    pub date_of_birth: NaiveDate,
    pub city: String,
    pub job_title: String,
    /// `Option` = the field may be left out of the JSON (becomes `None`).
    pub company_name: Option<String>,
    pub industry: String,

    /// The "purpose" and "details" keys of the JSON.
    ///
    /// `flatten` means these keys sit at the top level of the JSON instead of
    /// inside a nested "purpose" object.
    #[serde(flatten)]
    pub purpose: Purpose,
}

/// Why the user joined, together with the details that purpose needs.
///
/// Using an enum (instead of two optional fields) makes invalid input
/// impossible: a dating signup cannot carry matrimony details, and the right
/// details are always present.
///
/// `tag = "purpose"`: the JSON key that says which variant it is.
/// `content = "details"`: the JSON key that holds that variant's data.
/// `rename_all = "snake_case"`: `Dating` is written as "dating" in JSON.
#[derive(Debug, Deserialize)]
#[serde(tag = "purpose", content = "details", rename_all = "snake_case")]
pub enum Purpose {
    Dating(DatingDetails),
    Matrimony(MatrimonyDetails),
}

impl Purpose {
    /// Text stored in the `users.purpose` column.
    pub fn as_str(&self) -> &'static str {
        match self {
            Purpose::Dating(_) => "dating",
            Purpose::Matrimony(_) => "matrimony",
        }
    }
}

/// Details asked only from users who chose dating.
#[derive(Debug, Deserialize)]
pub struct DatingDetails {
    pub interested_in: InterestedIn,
    pub relationship_goal: RelationshipGoal,
    pub height_cm: Option<i16>,
    pub bio: Option<String>,
}

/// Details asked only from users who chose matrimony.
#[derive(Debug, Deserialize)]
pub struct MatrimonyDetails {
    pub religion: String,
    pub community: Option<String>,
    pub mother_tongue: String,
    pub marital_status: MaritalStatus,
    pub height_cm: i16,
    pub education: String,
    /// Annual income in lakhs per annum. Optional.
    pub annual_income_lpa: Option<i32>,
    pub profile_created_by: ProfileCreatedBy,
}

// ---------------------------------------------------------------------------
// Choice lists
//
// Each enum lists the only values allowed for a field. serde rejects any other
// value in the JSON. `as_str` gives the text saved in the database, which must
// match the CHECK constraints in the migrations.
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gender {
    Male,
    Female,
    NonBinary,
}

impl Gender {
    pub fn as_str(&self) -> &'static str {
        match self {
            Gender::Male => "male",
            Gender::Female => "female",
            Gender::NonBinary => "non_binary",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterestedIn {
    Men,
    Women,
    Everyone,
}

impl InterestedIn {
    pub fn as_str(&self) -> &'static str {
        match self {
            InterestedIn::Men => "men",
            InterestedIn::Women => "women",
            InterestedIn::Everyone => "everyone",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationshipGoal {
    SeriousRelationship,
    OpenToMarriage,
    FiguringItOut,
}

impl RelationshipGoal {
    pub fn as_str(&self) -> &'static str {
        match self {
            RelationshipGoal::SeriousRelationship => "serious_relationship",
            RelationshipGoal::OpenToMarriage => "open_to_marriage",
            RelationshipGoal::FiguringItOut => "figuring_it_out",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaritalStatus {
    NeverMarried,
    Divorced,
    Widowed,
    AwaitingDivorce,
}

impl MaritalStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            MaritalStatus::NeverMarried => "never_married",
            MaritalStatus::Divorced => "divorced",
            MaritalStatus::Widowed => "widowed",
            MaritalStatus::AwaitingDivorce => "awaiting_divorce",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileCreatedBy {
    #[serde(rename = "self")]
    Myself,
    Parent,
    Sibling,
    Relative,
    Friend,
}

impl ProfileCreatedBy {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProfileCreatedBy::Myself => "self",
            ProfileCreatedBy::Parent => "parent",
            ProfileCreatedBy::Sibling => "sibling",
            ProfileCreatedBy::Relative => "relative",
            ProfileCreatedBy::Friend => "friend",
        }
    }
}

// ---------------------------------------------------------------------------
// Validation
//
// serde already checked the types and the allowed choices. These checks cover
// rules serde cannot know about, such as minimum age or password length.
// ---------------------------------------------------------------------------

/// Minimum age to join. 18 is the legal minimum for dating apps in India.
const MIN_AGE: u32 = 18;
/// Minimum age for matrimony: 21 is the legal marriage age for men in India,
/// and is applied to everyone to keep one simple rule.
const MIN_MATRIMONY_AGE: u32 = 21;
const MIN_PASSWORD_LEN: usize = 8;
/// Upper limit on password length. Hashing cost grows with length, so without
/// a limit someone could send a huge "password" to keep the CPU busy.
const MAX_PASSWORD_LEN: usize = 128;
/// Longest possible email address, from the email standard (RFC 5321).
const MAX_EMAIL_LEN: usize = 254;
/// Limit for short text fields: names, city, job title, religion and so on.
/// Without limits, one request could store megabytes of text per field.
const MAX_SHORT_TEXT_LEN: usize = 100;
const MAX_BIO_LEN: usize = 500;
const MIN_HEIGHT_CM: i16 = 120;
const MAX_HEIGHT_CM: i16 = 230;
/// 10,000 LPA = 100 crore per year. Anything above is surely a typo.
const MAX_INCOME_LPA: i32 = 10_000;

impl SignupRequest {
    /// Checks the business rules. Returns the first problem found as a 400 error.
    pub fn validate(&self) -> Result<(), AppError> {
        // Email: a light check only. A full check happens later, when we send
        // a verification email.
        let email = self.email.trim();
        if email.len() < 3
            || email.len() > MAX_EMAIL_LEN
            || !email.contains('@')
            || email.contains(' ')
        {
            return Err(bad_request("Please enter a valid email address"));
        }

        // `chars().count()` counts characters; `len()` counts bytes, and
        // characters like "é" or Hindi letters take more than one byte.
        let password_len = self.password.chars().count();
        if password_len < MIN_PASSWORD_LEN {
            return Err(bad_request("Password must be at least 8 characters"));
        }
        if password_len > MAX_PASSWORD_LEN {
            return Err(bad_request("Password must be at most 128 characters"));
        }

        // Required text fields: not empty, not too long.
        require_text("full_name", &self.full_name)?;
        require_text("city", &self.city)?;
        require_text("job_title", &self.job_title)?;
        require_text("industry", &self.industry)?;
        // Optional text fields: only the length is checked.
        optional_text("company_name", &self.company_name)?;

        // Age check.
        let today = Utc::now().date_naive();
        // `years_since` returns None when the date is in the future.
        let Some(age) = today.years_since(self.date_of_birth) else {
            return Err(bad_request("date_of_birth cannot be in the future"));
        };
        if age < MIN_AGE {
            return Err(bad_request("You must be at least 18 years old to join"));
        }

        // Purpose-specific checks.
        match &self.purpose {
            Purpose::Dating(details) => {
                if let Some(height) = details.height_cm {
                    check_height(height)?;
                }
                if let Some(bio) = &details.bio {
                    if bio.chars().count() > MAX_BIO_LEN {
                        return Err(bad_request("bio must be at most 500 characters"));
                    }
                }
            }
            Purpose::Matrimony(details) => {
                if age < MIN_MATRIMONY_AGE {
                    return Err(bad_request("You must be at least 21 years old for matrimony"));
                }
                require_text("religion", &details.religion)?;
                require_text("mother_tongue", &details.mother_tongue)?;
                require_text("education", &details.education)?;
                optional_text("community", &details.community)?;
                check_height(details.height_cm)?;
                if let Some(income) = details.annual_income_lpa {
                    if !(0..=MAX_INCOME_LPA).contains(&income) {
                        return Err(bad_request("annual_income_lpa must be between 0 and 10000"));
                    }
                }
            }
        }

        Ok(())
    }
}

/// Fails if `value` is empty, only spaces, or longer than the short-text limit.
fn require_text(field: &str, value: &str) -> Result<(), AppError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(bad_request(&format!("{field} is required")));
    }
    check_max_len(field, value)
}

/// For optional fields: no value is fine, but a value must not be too long.
fn optional_text(field: &str, value: &Option<String>) -> Result<(), AppError> {
    match value {
        Some(text) => check_max_len(field, text.trim()),
        None => Ok(()),
    }
}

fn check_max_len(field: &str, value: &str) -> Result<(), AppError> {
    if value.chars().count() > MAX_SHORT_TEXT_LEN {
        return Err(bad_request(&format!(
            "{field} must be at most {MAX_SHORT_TEXT_LEN} characters"
        )));
    }
    Ok(())
}

fn check_height(height_cm: i16) -> Result<(), AppError> {
    if !(MIN_HEIGHT_CM..=MAX_HEIGHT_CM).contains(&height_cm) {
        return Err(bad_request("height_cm must be between 120 and 230"));
    }
    Ok(())
}

fn bad_request(message: &str) -> AppError {
    AppError::BadRequest(message.to_string())
}

// ---------------------------------------------------------------------------
// Response
// ---------------------------------------------------------------------------

/// Body returned after a successful signup.
#[derive(Debug, Serialize)]
pub struct SignupResponse {
    pub user_id: Uuid,
    pub email: String,
    pub purpose: &'static str,
    pub message: &'static str,
}
