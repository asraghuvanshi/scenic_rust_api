//! Lists the app shows in pickers. No token needed, so the app can load
//! them before or during signup.

use axum::extract::{Query, State};
use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::models::choices::{
    ChoiceOption, Children, Diet, FamilyStatus, FamilyType, FamilyValues, Gender, Habit, Manglik,
    MaritalStatus, MotherTongue, ProfileCreatedBy, Religion, ReportReason,
};
use crate::response::ApiResponse;
use crate::state::AppState;

const MAX_QUERY_LEN: usize = 50;

#[derive(Debug, Deserialize)]
pub struct ProfessionQuery {
    /// Optional search text, matched anywhere in the name.
    pub q: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Profession {
    pub id: i16,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct ProfessionCategory {
    pub category: String,
    pub professions: Vec<Profession>,
}

#[derive(Debug, Serialize)]
pub struct ProfessionList {
    pub categories: Vec<ProfessionCategory>,
    /// The app shows "My profession isn't listed" and sends profession_other.
    pub allow_custom: bool,
}

/// GET /api/meta/professions?q=doc
pub async fn professions(
    State(state): State<AppState>,
    Query(query): Query<ProfessionQuery>,
) -> AppResult<ApiResponse<ProfessionList>> {
    let search = query
        .q
        .map(|q| q.trim().chars().take(MAX_QUERY_LEN).collect::<String>())
        .filter(|q| !q.is_empty());

    // Categories come out in the order of their first id.
    let rows: Vec<(i16, String, String)> = sqlx::query_as(
        "SELECT id, category, name FROM professions
         WHERE is_active AND ($1::TEXT IS NULL OR name ILIKE '%' || $1 || '%')
         ORDER BY MIN(id) OVER (PARTITION BY category), sort_order",
    )
    .bind(search)
    .fetch_all(&state.db)
    .await?;

    let mut categories: Vec<ProfessionCategory> = Vec::new();
    for (id, category, name) in rows {
        match categories.last_mut() {
            Some(last) if last.category == category => last.professions.push(Profession { id, name }),
            _ => categories.push(ProfessionCategory {
                category,
                professions: vec![Profession { id, name }],
            }),
        }
    }

    Ok(ApiResponse::ok("Professions", ProfessionList { categories, allow_custom: true }))
}

#[derive(Debug, Serialize)]
pub struct Options {
    pub gender: Vec<ChoiceOption>,
    pub profile_created_by: Vec<ChoiceOption>,
    pub marital_status: Vec<ChoiceOption>,
    pub children: Vec<ChoiceOption>,
    pub religion: Vec<ChoiceOption>,
    pub mother_tongue: Vec<ChoiceOption>,
    pub manglik: Vec<ChoiceOption>,
    pub diet: Vec<ChoiceOption>,
    pub drinking: Vec<ChoiceOption>,
    pub smoking: Vec<ChoiceOption>,
    pub family_type: Vec<ChoiceOption>,
    pub family_values: Vec<ChoiceOption>,
    pub family_status: Vec<ChoiceOption>,
    pub report_reason: Vec<ChoiceOption>,
}

/// GET /api/meta/options: every fixed dropdown.
pub async fn options() -> ApiResponse<Options> {
    ApiResponse::ok(
        "Options",
        Options {
            gender: Gender::options(),
            profile_created_by: ProfileCreatedBy::options(),
            marital_status: MaritalStatus::options(),
            children: Children::options(),
            religion: Religion::options(),
            mother_tongue: MotherTongue::options(),
            manglik: Manglik::options(),
            diet: Diet::options(),
            drinking: Habit::options(),
            smoking: Habit::options(),
            family_type: FamilyType::options(),
            family_values: FamilyValues::options(),
            family_status: FamilyStatus::options(),
            report_reason: ReportReason::options(),
        },
    )
}
