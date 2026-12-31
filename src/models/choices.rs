use serde::{Deserialize, Serialize};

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

choice!(Habit {
    Never => "never",
    Socially => "socially",
    Regularly => "regularly",
});
