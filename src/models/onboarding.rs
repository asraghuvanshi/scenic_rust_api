//! Signup after step 1 (`POST /api/auth/signup`, which returns a token):
//! verify the email with the OTP code, then send the whole profile in one
//! `PUT /api/signup/profile` call. The profile can be sent again later to
//! change the answers. Afterwards the account is `active`.

use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::models::choices::{
    Diet, FamilyType, Gender, Habit, InterestedIn, MaritalStatus, Purpose, RelationshipGoal,
};
use crate::utils::validate::{
    MAX_BIO_LEN, MAX_INCOME_LPA, MAX_SHORT_TEXT_LEN, bad_request, check_height, optional_text,
    require_text,
};

/// Values of `users.completed_step`.
pub const STEP_ACCOUNT: i16 = 1;
pub const STEP_PROFILE: i16 = 2;

#[derive(Debug, Serialize)]
pub struct Progress {
    pub purpose: Purpose,
    pub status: &'static str,
    pub completed_step: i16,
    pub email_verified: bool,
    /// Screen to show: `"verify_email"`, then `"profile"`, then `null` when done.
    pub next_step: Option<&'static str>,
}

impl Progress {
    pub fn new(purpose: Purpose, completed_step: i16, email_verified: bool) -> Self {
        let profile_done = completed_step >= STEP_PROFILE;
        let next_step = if !email_verified {
            Some("verify_email")
        } else if !profile_done {
            Some("profile")
        } else {
            None
        };
        Progress {
            purpose,
            status: if profile_done { "active" } else { "onboarding" },
            completed_step,
            email_verified,
            next_step,
        }
    }
}

/// Basics, location and career fields sit at the top level of the JSON.
/// Exactly one of `dating_details` / `matrimony_details` is sent, matching
/// the purpose chosen at signup.
#[derive(Debug, Deserialize)]
pub struct ProfileRequest {
    #[serde(flatten)]
    pub basics: BasicsRequest,
    #[serde(flatten)]
    pub location: LocationRequest,
    #[serde(flatten)]
    pub career: CareerRequest,
    pub dating_details: Option<DatingDetailsRequest>,
    pub matrimony_details: Option<MatrimonyDetailsRequest>,
}

impl ProfileRequest {
    pub fn validate(&self, purpose: Purpose) -> Result<(), AppError> {
        self.basics.validate(purpose)?;
        self.location.validate()?;
        self.career.validate()?;

        match (purpose, &self.dating_details, &self.matrimony_details) {
            (Purpose::Dating, Some(details), None) => details.validate(),
            (Purpose::Matrimony, None, Some(details)) => details.validate(),
            (Purpose::Dating, _, _) => Err(bad_request(
                "This account is for dating: send dating_details, not matrimony_details",
            )),
            (Purpose::Matrimony, _, _) => Err(bad_request(
                "This account is for matrimony: send matrimony_details, not dating_details",
            )),
        }
    }
}

const MIN_DATING_AGE: u32 = 18;
/// Legal marriage ages in India.
const MIN_MARRIAGE_AGE_MALE: u32 = 21;
const MIN_MARRIAGE_AGE_FEMALE: u32 = 18;

#[derive(Debug, Deserialize)]
pub struct BasicsRequest {
    pub full_name: String,
    pub gender: Gender,
    pub date_of_birth: NaiveDate,
    pub height_cm: i16,
}

impl BasicsRequest {
    /// Age and gender rules differ between dating and matrimony.
    pub fn validate(&self, purpose: Purpose) -> Result<(), AppError> {
        require_text("full_name", &self.full_name)?;
        check_height(self.height_cm)?;

        let today = Utc::now().date_naive();
        let Some(age) = today.years_since(self.date_of_birth) else {
            return Err(bad_request("date_of_birth cannot be in the future"));
        };
        if age > 100 {
            return Err(bad_request("Please check your date_of_birth"));
        }

        match purpose {
            Purpose::Dating => {
                if age < MIN_DATING_AGE {
                    return Err(bad_request("You must be at least 18 years old to join"));
                }
            }
            Purpose::Matrimony => {
                let min_age = match self.gender {
                    Gender::Male => MIN_MARRIAGE_AGE_MALE,
                    Gender::Female => MIN_MARRIAGE_AGE_FEMALE,
                    Gender::NonBinary => {
                        return Err(bad_request("For matrimony, gender must be male or female"));
                    }
                };
                if age < min_age {
                    return Err(bad_request(format!(
                        "The legal marriage age is {min_age}, so the person must be at least {min_age}"
                    )));
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
pub struct LocationRequest {
    pub city: String,
    pub state: String,
    pub country: String,
    /// Optional GPS position, for distance-based matching. Both or neither.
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
                    return Err(bad_request("latitude or longitude is out of range"));
                }
                Ok(())
            }
            _ => Err(bad_request("Send both latitude and longitude, or neither")),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CareerRequest {
    pub education: String,
    pub job_title: String,
    pub company_name: Option<String>,
    pub industry: String,
    /// Lakhs per annum.
    pub annual_income_lpa: Option<i32>,
}

impl CareerRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        require_text("education", &self.education)?;
        require_text("job_title", &self.job_title)?;
        require_text("industry", &self.industry)?;
        optional_text("company_name", &self.company_name, MAX_SHORT_TEXT_LEN)?;
        if let Some(income) = self.annual_income_lpa {
            if !(0..=MAX_INCOME_LPA).contains(&income) {
                return Err(bad_request(format!(
                    "annual_income_lpa must be between 0 and {MAX_INCOME_LPA}"
                )));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
pub struct DatingDetailsRequest {
    pub interested_in: InterestedIn,
    pub relationship_goal: RelationshipGoal,
    pub bio: Option<String>,
    pub drinking: Option<Habit>,
    pub smoking: Option<Habit>,
}

impl DatingDetailsRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        optional_text("bio", &self.bio, MAX_BIO_LEN)
    }
}

#[derive(Debug, Deserialize)]
pub struct MatrimonyDetailsRequest {
    pub religion: String,
    /// Caste / community.
    pub community: Option<String>,
    pub mother_tongue: String,
    pub marital_status: MaritalStatus,
    pub has_children: Option<bool>,
    pub diet: Diet,
    pub family_type: Option<FamilyType>,
}

impl MatrimonyDetailsRequest {
    pub fn validate(&self) -> Result<(), AppError> {
        require_text("religion", &self.religion)?;
        require_text("mother_tongue", &self.mother_tongue)?;
        optional_text("community", &self.community, MAX_SHORT_TEXT_LEN)?;

        if self.marital_status != MaritalStatus::NeverMarried && self.has_children.is_none() {
            return Err(bad_request(
                "has_children is required when marital_status is not never_married",
            ));
        }
        Ok(())
    }

    pub fn has_children(&self) -> Option<bool> {
        match self.marital_status {
            MaritalStatus::NeverMarried => Some(false),
            _ => self.has_children,
        }
    }
}
