-- NULL until the author changes the text or photos.
ALTER TABLE posts ADD COLUMN edited_at TIMESTAMPTZ;
