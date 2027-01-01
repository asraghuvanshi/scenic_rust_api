-- Photos are now saved in two sizes. NULL for photos from before that.
ALTER TABLE post_photos ADD COLUMN thumb_key TEXT;

CREATE TABLE profile_photos (
    id          UUID PRIMARY KEY,
    user_id     UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    storage_key TEXT        NOT NULL,
    thumb_key   TEXT        NOT NULL,
    -- 0 is the main photo, shown on cards, posts and comments.
    position    SMALLINT    NOT NULL CHECK (position BETWEEN 0 AND 5),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    -- Deferrable so one UPDATE can swap positions: it is then checked at the
    -- end of the statement instead of row by row.
    CONSTRAINT profile_photos_position_key UNIQUE (user_id, position) DEFERRABLE INITIALLY IMMEDIATE
);
