CREATE TABLE users (
    id                UUID PRIMARY KEY,
    -- Always stored lowercase.
    email             TEXT        NOT NULL UNIQUE,
    -- E.164, e.g. +919876543210.
    phone             TEXT        UNIQUE,
    password_hash     TEXT        NOT NULL,
    -- Only 'active' profiles are shown to other users.
    status            TEXT        NOT NULL DEFAULT 'onboarding'
                                  CHECK (status IN ('onboarding', 'active')),
    -- 1 = account created, 2 = profile saved.
    completed_step    SMALLINT    NOT NULL DEFAULT 1 CHECK (completed_step BETWEEN 1 AND 2),
    terms_accepted_at TIMESTAMPTZ,
    email_verified_at TIMESTAMPTZ,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Columns after date_of_birth are nullable because the row is inserted first
-- and the rest is filled in by UPDATEs in the same transaction.
CREATE TABLE profiles (
    user_id           UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    full_name         TEXT        NOT NULL,
    gender            TEXT        NOT NULL CHECK (gender IN ('male', 'female', 'non_binary')),
    date_of_birth     DATE        NOT NULL,
    height_cm         SMALLINT    CHECK (height_cm BETWEEN 120 AND 230),
    city              TEXT,
    state             TEXT,
    country           TEXT,
    latitude          DOUBLE PRECISION CHECK (latitude  BETWEEN -90  AND 90),
    longitude         DOUBLE PRECISION CHECK (longitude BETWEEN -180 AND 180),
    education         TEXT,
    job_title         TEXT,
    company_name      TEXT,
    industry          TEXT,
    -- Lakhs per annum.
    annual_income_lpa INTEGER     CHECK (annual_income_lpa >= 0),
    created_at        TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE dating_details (
    user_id           UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    interested_in     TEXT        NOT NULL CHECK (interested_in IN ('men', 'women', 'everyone')),
    relationship_goal TEXT        NOT NULL CHECK (relationship_goal IN ('serious_relationship', 'open_to_marriage', 'figuring_it_out')),
    bio               TEXT,
    drinking          TEXT        CHECK (drinking IN ('never', 'socially', 'regularly')),
    smoking           TEXT        CHECK (smoking  IN ('never', 'socially', 'regularly')),
    created_at        TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- At most one live code per user. Kept out of users because it will move to Redis.
CREATE TABLE email_otps (
    user_id           UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    -- HMAC-SHA256 of the code; the code itself is never stored.
    code_hash         BYTEA       NOT NULL,
    expires_at        TIMESTAMPTZ NOT NULL,
    attempts          SMALLINT    NOT NULL DEFAULT 0,
    last_sent_at      TIMESTAMPTZ NOT NULL,
    -- Sends since window_started_at, for the per-hour limit.
    send_count        SMALLINT    NOT NULL DEFAULT 1,
    window_started_at TIMESTAMPTZ NOT NULL
);
