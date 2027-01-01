use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::models::choices::{
    Children, Diet, FamilyStatus, FamilyType, FamilyValues, Gender, Habit, Manglik, MaritalStatus,
    MotherTongue, ProfileCreatedBy, Religion,
};
use crate::utils::validate::{
    MAX_ABOUT_LEN, MAX_INCOME_LPA, MAX_SHORT_TEXT_LEN, check_height, clean_optional,
    optional_text, require_text,
};

pub const STEP_ACCOUNT: i16 = 1;
pub const STEP_PROFILE: i16 = 2;

#[derive(Debug, Serialize)]
pub struct Progress {
    pub status: &'static str,
    pub completed_step: i16,
    pub email_verified: bool,
    pub next_step: Option<&'static str>,
}

impl Progress {
    pub fn new(completed_step: i16, email_verified: bool) -> Self {
        let profile_done = completed_step >= STEP_PROFILE;
        let next_step = if !email_verified {
            Some("verify_email")
        } else if !profile_done {
            Some("profile")
        } else {
            None
        };
        Progress {
            status: if profile_done { "active" } else { "onboarding" },
            completed_step,
            email_verified,
            next_step,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ProfileRequest {
    #[serde(flatten)]
    pub basics: BasicsRequest,
    #[serde(flatten)]
    pub location: LocationRequest,
    #[serde(flatten)]
    pub career: CareerRequest,
    #[serde(flatten)]
    pub matrimony: MatrimonyRequest,
}

impl ProfileRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        self.basics.validate()?;
        self.location.validate()?;
        self.career.validate()?;
        self.matrimony.validate()
    }
}

const MIN_AGE: u32 = 18;

#[derive(Debug, Deserialize)]
pub struct BasicsRequest {
    pub full_name: String,
    pub gender: Gender,
    pub date_of_birth: NaiveDate,
    pub height_cm: i16,
}

impl BasicsRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        require_text("full_name", &self.full_name)?;
        check_height(self.height_cm)?;

        let today = Utc::now().date_naive();
        let Some(age) = today.years_since(self.date_of_birth) else {
            return Err(AppError::validation("date_of_birth cannot be in the future"));
        };
        if age > 100 {
            return Err(AppError::validation("Please check your date_of_birth"));
        }

        if age < MIN_AGE {
            return Err(AppError::validation("You must be at least 18 years old to join"));
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
pub struct LocationRequest {
    pub city: String,
    pub state: String,
    pub country: String,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

impl LocationRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        require_text("city", &self.city)?;
        require_text("state", &self.state)?;
        require_text("country", &self.country)?;

        match (self.latitude, self.longitude) {
            (None, None) => Ok(()),
            (Some(lat), Some(lng)) => {
                if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lng) {
                    return Err(AppError::validation("latitude or longitude is out of range"));
                }
                Ok(())
            }
            _ => Err(AppError::validation("Send both latitude and longitude, or neither")),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CareerRequest {
    pub education: String,
    /// An id from GET /api/meta/professions ...
    pub profession_id: Option<i16>,
    /// ... or, when the profession is not listed, the user's own text.
    pub profession_other: Option<String>,
    pub company_name: Option<String>,
    pub annual_income_lpa: Option<i32>,
}

impl CareerRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        require_text("education", &self.education)?;
        match (self.profession_id, clean_optional(&self.profession_other)) {
            (Some(_), None) => {}
            (None, Some(_)) => optional_text("profession_other", &self.profession_other, MAX_SHORT_TEXT_LEN)?,
            (None, None) => {
                return Err(AppError::validation(
                    "Choose a profession from the list or type your own in profession_other",
                ));
            }
            (Some(_), Some(_)) => {
                return Err(AppError::validation(
                    "Send either profession_id or profession_other, not both",
                ));
            }
        }
        optional_text("company_name", &self.company_name, MAX_SHORT_TEXT_LEN)?;
        if let Some(income) = self.annual_income_lpa {
            if !(0..=MAX_INCOME_LPA).contains(&income) {
                return Err(AppError::validation(format!(
                    "annual_income_lpa must be between 0 and {MAX_INCOME_LPA}"
                )));
            }
        }
        Ok(())
    }
}

const MAX_SIBLINGS: i16 = 20;

#[derive(Debug, Deserialize)]
pub struct MatrimonyRequest {
    pub profile_created_by: ProfileCreatedBy,
    pub marital_status: MaritalStatus,
    pub children: Option<Children>,
    pub religion: Religion,
    pub caste: Option<String>,
    pub mother_tongue: MotherTongue,
    pub manglik: Option<Manglik>,
    pub diet: Diet,
    pub drinking: Option<Habit>,
    pub smoking: Option<Habit>,
    pub family_type: FamilyType,
    pub family_values: FamilyValues,
    pub family_status: Option<FamilyStatus>,
    pub father_occupation: Option<String>,
    pub mother_occupation: Option<String>,
    pub brothers: Option<i16>,
    pub sisters: Option<i16>,
    pub about_me: Option<String>,
}

impl MatrimonyRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        if self.marital_status == MaritalStatus::NeverMarried {
            if self.children.is_some() {
                return Err(AppError::validation(
                    "Leave out children when marital_status is never_married",
                ));
            }
        } else if self.children.is_none() {
            return Err(AppError::validation("children is required for this marital_status"));
        }
        optional_text("caste", &self.caste, MAX_SHORT_TEXT_LEN)?;
        optional_text("father_occupation", &self.father_occupation, MAX_SHORT_TEXT_LEN)?;
        optional_text("mother_occupation", &self.mother_occupation, MAX_SHORT_TEXT_LEN)?;
        for (field, count) in [("brothers", self.brothers), ("sisters", self.sisters)] {
            if let Some(count) = count {
                if !(0..=MAX_SIBLINGS).contains(&count) {
                    return Err(AppError::validation(format!(
                        "{field} must be between 0 and {MAX_SIBLINGS}"
                    )));
                }
            }
        }
        optional_text("about_me", &self.about_me, MAX_ABOUT_LEN)
    }
}
