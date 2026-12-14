-- Details every user has, whether they chose dating or matrimony.
CREATE TABLE profiles (
    -- One profile per user, so user_id is also the primary key.
    -- ON DELETE CASCADE: deleting a user deletes their profile too.
    user_id       UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    full_name     TEXT        NOT NULL,
    gender        TEXT        NOT NULL CHECK (gender IN ('male', 'female', 'non_binary')),
    date_of_birth DATE        NOT NULL,
    city          TEXT        NOT NULL,
    -- Professional details: Scenic is for working professionals.
    job_title     TEXT        NOT NULL,
    -- Optional: some users prefer not to name their employer.
    company_name  TEXT,
    industry      TEXT        NOT NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
