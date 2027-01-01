-- A user can have one live code per purpose: verifying the email and
-- resetting the password do not overwrite each other.
ALTER TABLE email_otps
    ADD COLUMN purpose TEXT NOT NULL DEFAULT 'verify_email'
        CHECK (purpose IN ('verify_email', 'reset_password'));
ALTER TABLE email_otps ALTER COLUMN purpose DROP DEFAULT;
ALTER TABLE email_otps DROP CONSTRAINT email_otps_pkey;
ALTER TABLE email_otps ADD PRIMARY KEY (user_id, purpose);

-- Issued once the reset code is verified; exchanged for a new password.
-- One per user: verifying a new code replaces the old token.
CREATE TABLE password_resets (
    user_id    UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    -- SHA-256 of the token; the token itself is never stored.
    token_hash BYTEA       NOT NULL UNIQUE,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
