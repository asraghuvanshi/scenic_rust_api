CREATE TABLE refresh_tokens (
    id         UUID PRIMARY KEY,
    user_id    UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- Every token rotated from one login shares a family. Presenting an
    -- already-used token revokes the whole family (likely stolen).
    family_id  UUID        NOT NULL,
    -- SHA-256 of the token; the token itself is never stored.
    token_hash BYTEA       NOT NULL UNIQUE,
    expires_at TIMESTAMPTZ NOT NULL,
    -- Set when exchanged for a new token.
    used_at    TIMESTAMPTZ,
    -- Set on logout or when reuse is detected.
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX refresh_tokens_user_id_idx ON refresh_tokens (user_id);
CREATE INDEX refresh_tokens_family_id_idx ON refresh_tokens (family_id);
