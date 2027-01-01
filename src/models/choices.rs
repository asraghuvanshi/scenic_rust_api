use serde::{Deserialize, Serialize};

/// One entry of a dropdown, as GET /api/meta/options sends it.
#[derive(Debug, Serialize)]
pub struct ChoiceOption {
    pub value: &'static str,
    pub label: &'static str,
}

/// Defines an enum whose JSON form is `value`, plus the list of
/// `{ value, label }` the app shows. Keep values in step with the CHECK
/// constraints in the migrations.
macro_rules! choice {
    ($name:ident { $($variant:ident => $value:literal, $label:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
        pub enum $name {
            $( #[serde(rename = $value)] $variant ),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $( $name::$variant => $value ),+
                }
            }

            pub fn options() -> Vec<ChoiceOption> {
                vec![$( ChoiceOption { value: $value, label: $label } ),+]
            }
        }
    };
}

choice!(Gender {
    Male => "male", "Male",
    Female => "female", "Female",
});

choice!(ProfileCreatedBy {
    MySelf => "self", "Myself",
    Parent => "parent", "Parent",
    Sibling => "sibling", "Brother / Sister",
    Relative => "relative", "Relative",
    Friend => "friend", "Friend",
});

choice!(MaritalStatus {
    NeverMarried => "never_married", "Never married",
    Divorced => "divorced", "Divorced",
    Widowed => "widowed", "Widowed",
    AwaitingDivorce => "awaiting_divorce", "Awaiting divorce",
    Annulled => "annulled", "Annulled",
});

choice!(Children {
    None => "none", "No children",
    LivingTogether => "living_together", "Yes, living with me",
    NotLivingTogether => "not_living_together", "Yes, not living with me",
});

choice!(Religion {
    Hindu => "hindu", "Hindu",
    Muslim => "muslim", "Muslim",
    Christian => "christian", "Christian",
    Sikh => "sikh", "Sikh",
    Jain => "jain", "Jain",
    Buddhist => "buddhist", "Buddhist",
    Parsi => "parsi", "Parsi",
    Jewish => "jewish", "Jewish",
    Spiritual => "spiritual", "Spiritual",
    NoReligion => "no_religion", "No religion",
    Other => "other", "Other",
});

choice!(MotherTongue {
    Hindi => "hindi", "Hindi",
    English => "english", "English",
    Bengali => "bengali", "Bengali",
    Marathi => "marathi", "Marathi",
    Telugu => "telugu", "Telugu",
    Tamil => "tamil", "Tamil",
    Gujarati => "gujarati", "Gujarati",
    Urdu => "urdu", "Urdu",
    Kannada => "kannada", "Kannada",
    Odia => "odia", "Odia",
    Malayalam => "malayalam", "Malayalam",
    Punjabi => "punjabi", "Punjabi",
    Assamese => "assamese", "Assamese",
    Maithili => "maithili", "Maithili",
    Konkani => "konkani", "Konkani",
    Sindhi => "sindhi", "Sindhi",
    Kashmiri => "kashmiri", "Kashmiri",
    Nepali => "nepali", "Nepali",
    Other => "other", "Other",
});

choice!(Manglik {
    Yes => "yes", "Yes",
    No => "no", "No",
    Partial => "partial", "Partial (Anshik)",
    DontKnow => "dont_know", "Don't know",
});

choice!(Diet {
    Vegetarian => "vegetarian", "Vegetarian",
    Eggetarian => "eggetarian", "Eggetarian",
    NonVegetarian => "non_vegetarian", "Non-vegetarian",
    Vegan => "vegan", "Vegan",
    Jain => "jain", "Jain",
});

choice!(Habit {
    Never => "never", "Never",
    Occasionally => "occasionally", "Occasionally",
    Regularly => "regularly", "Regularly",
});

choice!(FamilyType {
    Joint => "joint", "Joint family",
    Nuclear => "nuclear", "Nuclear family",
});

choice!(FamilyValues {
    Traditional => "traditional", "Traditional",
    Moderate => "moderate", "Moderate",
    Liberal => "liberal", "Liberal",
});

choice!(FamilyStatus {
    MiddleClass => "middle_class", "Middle class",
    UpperMiddleClass => "upper_middle_class", "Upper middle class",
    Rich => "rich", "Rich",
    Affluent => "affluent", "Affluent",
});

choice!(ReportReason {
    FakeProfile => "fake_profile", "Fake profile",
    Harassment => "harassment", "Harassment or abuse",
    InappropriateContent => "inappropriate_content", "Inappropriate photos or text",
    Scam => "scam", "Asking for money or a scam",
    Spam => "spam", "Spam",
    Underage => "underage", "Under 18",
    AlreadyMarried => "already_married", "Already married",
    Other => "other", "Something else",
});
