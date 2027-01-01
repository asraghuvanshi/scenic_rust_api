-- Messages members send from Help & support in the app.
CREATE TABLE support_requests (
    id         UUID PRIMARY KEY,
    user_id    UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    topic      TEXT        NOT NULL CHECK (topic IN ('account', 'profile', 'interests', 'safety', 'bug', 'other')),
    message    TEXT        NOT NULL,
    status     TEXT        NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'closed')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX support_requests_user_idx ON support_requests (user_id);
CREATE INDEX support_requests_open_idx ON support_requests (created_at) WHERE status = 'open';
