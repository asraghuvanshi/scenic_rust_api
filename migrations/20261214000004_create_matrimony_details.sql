-- Extra details for users who chose matrimony.
CREATE TABLE matrimony_details (
    user_id            UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    religion           TEXT        NOT NULL,
    -- Caste / community is optional.
    community          TEXT,
    mother_tongue      TEXT        NOT NULL,
    marital_status     TEXT        NOT NULL CHECK (marital_status IN ('never_married', 'divorced', 'widowed', 'awaiting_divorce')),
    height_cm          SMALLINT    NOT NULL CHECK (height_cm BETWEEN 120 AND 230),
    education          TEXT        NOT NULL,
    -- Income in lakhs per annum (LPA). Optional, many users keep it private.
    annual_income_lpa  INTEGER     CHECK (annual_income_lpa >= 0),
    -- Who filled in the profile. In matrimony, parents often create it.
    profile_created_by TEXT        NOT NULL CHECK (profile_created_by IN ('self', 'parent', 'sibling', 'relative', 'friend')),
    created_at         TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
