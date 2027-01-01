CREATE TABLE blocks (
    blocker_id UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    blocked_id UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (blocker_id, blocked_id),
    CHECK (blocker_id <> blocked_id)
);

-- Blocking hides both ways, so it is looked up from either side.
CREATE INDEX blocks_blocked_idx ON blocks (blocked_id, blocker_id);

CREATE TABLE reports (
    id               UUID PRIMARY KEY,
    reporter_id      UUID        REFERENCES users(id) ON DELETE SET NULL,
    -- The member reported, or the author of the post or comment.
    reported_user_id UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    target_type      TEXT        NOT NULL CHECK (target_type IN ('user', 'post', 'comment')),
    -- Id of that user, post or comment. Not a foreign key: the report must
    -- outlive a post its author deletes.
    target_id        UUID        NOT NULL,
    reason           TEXT        NOT NULL CHECK (reason IN ('fake_profile', 'harassment', 'inappropriate_content', 'scam', 'spam', 'underage', 'already_married', 'other')),
    details          TEXT,
    -- The text as it was when reported.
    reported_text    TEXT,
    status           TEXT        NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'actioned', 'dismissed')),
    created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (reporter_id, target_type, target_id)
);

CREATE INDEX reports_open_idx ON reports (created_at) WHERE status = 'open';
CREATE INDEX reports_user_idx ON reports (reported_user_id);
