-- Login account. One row per person.
CREATE TABLE users (
    id            UUID PRIMARY KEY,
    -- Stored in lowercase so "Amit@Mail.com" and "amit@mail.com" are the same account.
    email         TEXT        NOT NULL UNIQUE,
    -- Argon2 hash of the password. The plain password is never stored.
    password_hash TEXT        NOT NULL,
    -- What the user is here for. Decides which details table is used.
    -- Kept on the account so a later "switch purpose" API only changes this column.
    purpose       TEXT        NOT NULL CHECK (purpose IN ('dating', 'matrimony')),
    created_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
