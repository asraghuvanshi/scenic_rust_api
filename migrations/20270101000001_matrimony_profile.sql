-- Scenic is matrimony-only: dating questions go, matrimony questions come in,
-- and profession is picked from a list (or typed in when it is not listed).

DROP TABLE dating_details;

-- Ids are written out so they are the same in every environment; the app
-- stores them. Never reuse an id: set is_active = FALSE to retire one.
CREATE TABLE professions (
    id         SMALLINT PRIMARY KEY,
    category   TEXT     NOT NULL,
    name       TEXT     NOT NULL UNIQUE,
    sort_order SMALLINT NOT NULL,
    is_active  BOOLEAN  NOT NULL DEFAULT TRUE
);

INSERT INTO professions (id, category, name, sort_order) VALUES
    -- Engineering & technology
    (1,  'Engineering & Technology', 'Software Engineer', 1),
    (2,  'Engineering & Technology', 'Data Scientist / Analyst', 2),
    (3,  'Engineering & Technology', 'Product Manager', 3),
    (4,  'Engineering & Technology', 'UI / UX Designer', 4),
    (5,  'Engineering & Technology', 'IT / Network Engineer', 5),
    (6,  'Engineering & Technology', 'Civil Engineer', 6),
    (7,  'Engineering & Technology', 'Mechanical Engineer', 7),
    (8,  'Engineering & Technology', 'Electrical / Electronics Engineer', 8),
    (9,  'Engineering & Technology', 'Architect', 9),
    -- Medical & healthcare
    (20, 'Medical & Healthcare', 'Doctor', 1),
    (21, 'Medical & Healthcare', 'Surgeon', 2),
    (22, 'Medical & Healthcare', 'Dentist', 3),
    (23, 'Medical & Healthcare', 'Nurse', 4),
    (24, 'Medical & Healthcare', 'Pharmacist', 5),
    (25, 'Medical & Healthcare', 'Physiotherapist', 6),
    (26, 'Medical & Healthcare', 'Psychologist / Therapist', 7),
    (27, 'Medical & Healthcare', 'Veterinarian', 8),
    -- Finance & business
    (40, 'Finance & Business', 'Chartered Accountant', 1),
    (41, 'Finance & Business', 'Company Secretary', 2),
    (42, 'Finance & Business', 'Banker', 3),
    (43, 'Finance & Business', 'Investment / Finance Professional', 4),
    (44, 'Finance & Business', 'Business Owner / Entrepreneur', 5),
    (45, 'Finance & Business', 'Consultant', 6),
    (46, 'Finance & Business', 'Sales / Marketing Professional', 7),
    (47, 'Finance & Business', 'HR Professional', 8),
    (48, 'Finance & Business', 'Operations / Supply Chain', 9),
    -- Government & defence
    (60, 'Government & Defence', 'IAS / IPS / IFS Officer', 1),
    (61, 'Government & Defence', 'Government Employee', 2),
    (62, 'Government & Defence', 'Army / Navy / Air Force', 3),
    (63, 'Government & Defence', 'Police', 4),
    (64, 'Government & Defence', 'PSU Employee', 5),
    -- Legal
    (80, 'Legal', 'Lawyer / Advocate', 1),
    (81, 'Legal', 'Judge', 2),
    (82, 'Legal', 'Legal Advisor', 3),
    -- Education & research
    (100, 'Education & Research', 'Teacher', 1),
    (101, 'Education & Research', 'Professor / Lecturer', 2),
    (102, 'Education & Research', 'Scientist / Researcher', 3),
    -- Creative & media
    (120, 'Creative & Media', 'Journalist', 1),
    (121, 'Creative & Media', 'Content Creator', 2),
    (122, 'Creative & Media', 'Designer', 3),
    (123, 'Creative & Media', 'Photographer', 4),
    (124, 'Creative & Media', 'Artist / Musician', 5),
    -- Other fields
    (140, 'Other Fields', 'Pilot', 1),
    (141, 'Other Fields', 'Cabin Crew', 2),
    (142, 'Other Fields', 'Hotel / Hospitality', 3),
    (143, 'Other Fields', 'Agriculture / Farming', 4),
    (144, 'Other Fields', 'Real Estate', 5),
    (145, 'Other Fields', 'Student', 6),
    (146, 'Other Fields', 'Not Working', 7);

ALTER TABLE profiles
    DROP COLUMN job_title,
    DROP COLUMN industry,
    ADD COLUMN profession_id SMALLINT REFERENCES professions(id),
    -- Typed in by the user when their profession is not in the list.
    ADD COLUMN profession_other TEXT,
    ADD CONSTRAINT profiles_one_profession
        CHECK (profession_id IS NULL OR profession_other IS NULL);

CREATE TABLE matrimony_details (
    user_id            UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    profile_created_by TEXT     NOT NULL CHECK (profile_created_by IN ('self', 'parent', 'sibling', 'relative', 'friend')),
    marital_status     TEXT     NOT NULL CHECK (marital_status IN ('never_married', 'divorced', 'widowed', 'awaiting_divorce', 'annulled')),
    -- Only asked when marital_status is not never_married.
    children           TEXT     CHECK (children IN ('none', 'living_together', 'not_living_together')),
    religion           TEXT     NOT NULL CHECK (religion IN ('hindu', 'muslim', 'christian', 'sikh', 'jain', 'buddhist', 'parsi', 'jewish', 'spiritual', 'no_religion', 'other')),
    caste              TEXT,
    mother_tongue      TEXT     NOT NULL CHECK (mother_tongue IN ('hindi', 'english', 'bengali', 'marathi', 'telugu', 'tamil', 'gujarati', 'urdu', 'kannada', 'odia', 'malayalam', 'punjabi', 'assamese', 'maithili', 'konkani', 'sindhi', 'kashmiri', 'nepali', 'other')),
    manglik            TEXT     CHECK (manglik IN ('yes', 'no', 'partial', 'dont_know')),
    diet               TEXT     NOT NULL CHECK (diet IN ('vegetarian', 'eggetarian', 'non_vegetarian', 'vegan', 'jain')),
    drinking           TEXT     CHECK (drinking IN ('never', 'occasionally', 'regularly')),
    smoking            TEXT     CHECK (smoking  IN ('never', 'occasionally', 'regularly')),
    family_type        TEXT     NOT NULL CHECK (family_type IN ('joint', 'nuclear')),
    family_values      TEXT     NOT NULL CHECK (family_values IN ('traditional', 'moderate', 'liberal')),
    family_status      TEXT     CHECK (family_status IN ('middle_class', 'upper_middle_class', 'rich', 'affluent')),
    father_occupation  TEXT,
    mother_occupation  TEXT,
    brothers           SMALLINT CHECK (brothers BETWEEN 0 AND 20),
    sisters            SMALLINT CHECK (sisters  BETWEEN 0 AND 20),
    about_me           TEXT,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
