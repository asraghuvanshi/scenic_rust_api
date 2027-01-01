-- Location from the phone's GPS, the home feed (posts, photos, likes,
-- comments) and indexes for profile suggestions.

ALTER TABLE profiles ADD COLUMN location_updated_at TIMESTAMPTZ;

CREATE INDEX profiles_gender_idx ON profiles (gender);

CREATE TABLE posts (
    id         UUID PRIMARY KEY,
    user_id    UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- NULL for a photo-only post. The API makes sure a post has text or photos.
    body       TEXT        CHECK (char_length(body) <= 2000),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Feed pages are read newest first by (created_at, id).
CREATE INDEX posts_feed_idx ON posts (created_at DESC, id DESC);
CREATE INDEX posts_user_idx ON posts (user_id, created_at DESC, id DESC);

CREATE TABLE post_photos (
    id          UUID PRIMARY KEY,
    post_id     UUID     NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    -- Where the storage service keeps the file, e.g. posts/<uuid>.jpg.
    storage_key TEXT     NOT NULL,
    position    SMALLINT NOT NULL CHECK (position BETWEEN 0 AND 3),
    UNIQUE (post_id, position)
);

CREATE TABLE post_likes (
    post_id    UUID        NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    user_id    UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (post_id, user_id)
);

CREATE TABLE post_comments (
    id         UUID PRIMARY KEY,
    post_id    UUID        NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    user_id    UUID        NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    body       TEXT        NOT NULL CHECK (char_length(body) BETWEEN 1 AND 500),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX post_comments_post_idx ON post_comments (post_id, created_at, id);
