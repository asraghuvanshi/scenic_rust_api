//! Fixed choice lists. The text values must match the CHECK constraints in
//! the migrations; any other value in the JSON is rejected with 422.

use serde::{Deserialize, Serialize};

/// Defines the enum and its `as_str` from one list, so the JSON text and the
/// database text cannot drift apart.
macro_rules! choice {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
        pub enum $name {
            $( #[serde(rename = $text)] $variant ),+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $( $name::$variant => $text ),+
                }
            }
        }
    };
}

choice!(Purpose {
    Dating => "dating",
    Matrimony => "matrimony",
});

impl Purpose {
    pub fn from_db(text: &str) -> Option<Self> {
        match text {
            "dating" => Some(Purpose::Dating),
            "matrimony" => Some(Purpose::Matrimony),
            _ => None,
        }
    }
}

choice!(ProfileCreatedBy {
    Myself => "self",
    Parent => "parent",
    Sibling => "sibling",
    Relative => "relative",
    Friend => "friend",
});

choice!(Gender {
    Male => "male",
    Female => "female",
    NonBinary => "non_binary",
});

choice!(InterestedIn {
    Men => "men",
    Women => "women",
    Everyone => "everyone",
});

choice!(RelationshipGoal {
    SeriousRelationship => "serious_relationship",
    OpenToMarriage => "open_to_marriage",
    FiguringItOut => "figuring_it_out",
});

// Used for both drinking and smoking.
choice!(Habit {
    Never => "never",
    Socially => "socially",
    Regularly => "regularly",
});

choice!(MaritalStatus {
    NeverMarried => "never_married",
    Divorced => "divorced",
    Widowed => "widowed",
    AwaitingDivorce => "awaiting_divorce",
});

choice!(Diet {
    Vegetarian => "vegetarian",
    NonVegetarian => "non_vegetarian",
    Eggetarian => "eggetarian",
    Vegan => "vegan",
    Jain => "jain",
});

choice!(FamilyType {
    Joint => "joint",
    Nuclear => "nuclear",
});
