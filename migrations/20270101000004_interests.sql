-- One member asking another to connect. One row per direction: sending again
-- after withdrawing reuses the row.
CREATE TABLE interests (
    id           UUID PRIMARY KEY,
    sender_id    UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    receiver_id  UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    status       TEXT        NOT NULL DEFAULT 'pending'
                             CHECK (status IN ('pending', 'accepted', 'declined', 'withdrawn')),
    sent_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    -- When it was accepted, declined or withdrawn.
    closed_at    TIMESTAMPTZ,
    CHECK (sender_id <> receiver_id),
    CHECK ((status = 'pending') = (closed_at IS NULL)),
    UNIQUE (sender_id, receiver_id)
);

CREATE INDEX interests_sent_idx ON interests (sender_id, sent_at DESC, id DESC);
CREATE INDEX interests_received_idx ON interests (receiver_id, sent_at DESC, id DESC);
