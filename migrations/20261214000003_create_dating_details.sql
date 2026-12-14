-- Extra details for users who chose dating.
-- A separate table (instead of extra columns on profiles) lets one user have
-- both dating and matrimony details, which makes switching purpose easy later.
CREATE TABLE dating_details (
    user_id           UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    -- Who they want to see.
    interested_in     TEXT        NOT NULL CHECK (interested_in IN ('men', 'women', 'everyone')),
    -- What kind of relationship they are looking for.
    relationship_goal TEXT        NOT NULL CHECK (relationship_goal IN ('serious_relationship', 'open_to_marriage', 'figuring_it_out')),
    height_cm         SMALLINT    CHECK (height_cm BETWEEN 120 AND 230),
    bio               TEXT,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
