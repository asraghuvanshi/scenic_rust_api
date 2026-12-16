-- Multi-step signup: the profile is filled in over several requests, so
-- columns asked in a later step must allow NULL until then. The API checks
-- required fields per step; users.status becomes 'active' after the last one.

-- ---------------------------------------------------------------------------
-- users
-- ---------------------------------------------------------------------------
ALTER TABLE users
    -- E.164, e.g. +919876543210. Required by the API; nullable only for older accounts.
    ADD COLUMN phone              TEXT UNIQUE,
    -- Only 'active' profiles will be shown to other users.
    ADD COLUMN status             TEXT        NOT NULL DEFAULT 'onboarding'
                                  CHECK (status IN ('onboarding', 'active')),
    -- Highest step finished: 1 = account created ... 5 = all done.
    ADD COLUMN completed_step     SMALLINT    NOT NULL DEFAULT 1
                                  CHECK (completed_step BETWEEN 1 AND 5),
    ADD COLUMN terms_accepted_at  TIMESTAMPTZ,
    -- Asked at step 1: in matrimony a parent often signs up for their child.
    ADD COLUMN profile_created_by TEXT
                                  CHECK (profile_created_by IN ('self', 'parent', 'sibling', 'relative', 'friend'));

-- Accounts created with the old one-shot signup already have every detail.
UPDATE users SET status = 'active', completed_step = 5;

-- ---------------------------------------------------------------------------
-- profiles: details common to dating and matrimony
-- ---------------------------------------------------------------------------
ALTER TABLE profiles
    ALTER COLUMN city      DROP NOT NULL,
    ALTER COLUMN job_title DROP NOT NULL,
    ALTER COLUMN industry  DROP NOT NULL,
    -- Height, education and income apply to both purposes, so they move here.
    ADD COLUMN height_cm         SMALLINT CHECK (height_cm BETWEEN 120 AND 230),
    ADD COLUMN state             TEXT,
    ADD COLUMN country           TEXT,
    -- For "within N km" matching in dating.
    ADD COLUMN latitude          DOUBLE PRECISION CHECK (latitude  BETWEEN -90  AND 90),
    ADD COLUMN longitude         DOUBLE PRECISION CHECK (longitude BETWEEN -180 AND 180),
    ADD COLUMN education         TEXT,
    ADD COLUMN annual_income_lpa INTEGER CHECK (annual_income_lpa >= 0);

-- Copy values out of the details tables before their columns are dropped.
UPDATE profiles p
SET height_cm         = m.height_cm,
    education         = m.education,
    annual_income_lpa = m.annual_income_lpa
FROM matrimony_details m
WHERE m.user_id = p.user_id;

UPDATE profiles p
SET height_cm = d.height_cm
FROM dating_details d
WHERE d.user_id = p.user_id AND p.height_cm IS NULL;

UPDATE users u
SET profile_created_by = m.profile_created_by
FROM matrimony_details m
WHERE m.user_id = u.id;

-- ---------------------------------------------------------------------------
-- dating_details
-- ---------------------------------------------------------------------------
ALTER TABLE dating_details
    DROP COLUMN height_cm,
    ADD COLUMN drinking TEXT CHECK (drinking IN ('never', 'socially', 'regularly')),
    ADD COLUMN smoking  TEXT CHECK (smoking  IN ('never', 'socially', 'regularly'));

-- ---------------------------------------------------------------------------
-- matrimony_details
-- ---------------------------------------------------------------------------
ALTER TABLE matrimony_details
    DROP COLUMN height_cm,
    DROP COLUMN education,
    DROP COLUMN annual_income_lpa,
    DROP COLUMN profile_created_by,
    -- Needed when marital_status is not 'never_married'.
    ADD COLUMN has_children BOOLEAN,
    ADD COLUMN diet         TEXT CHECK (diet IN ('vegetarian', 'non_vegetarian', 'eggetarian', 'vegan', 'jain')),
    ADD COLUMN family_type  TEXT CHECK (family_type IN ('joint', 'nuclear'));
