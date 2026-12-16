-- Email verification by one-time code (OTP).

-- NULL until the user enters the code sent to their email.
ALTER TABLE users ADD COLUMN email_verified_at TIMESTAMPTZ;

-- The current code of each user, at most one. Temporary data: it will move to
-- Redis later, which is why it is kept apart from the users table.
CREATE TABLE email_otps (
    user_id           UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    -- HMAC-SHA256 of the code; the code itself is never stored.
    code_hash         BYTEA       NOT NULL,
    expires_at        TIMESTAMPTZ NOT NULL,
    -- Wrong guesses for this code. Reset when a new code is sent.
    attempts          SMALLINT    NOT NULL DEFAULT 0,
    -- For the wait between two sends.
    last_sent_at      TIMESTAMPTZ NOT NULL,
    -- Sends since window_started_at, for the per-hour limit.
    send_count        SMALLINT    NOT NULL DEFAULT 1,
    window_started_at TIMESTAMPTZ NOT NULL
);
