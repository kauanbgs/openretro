-- Players' own pictures for their icon, profile banner and profile
-- background (shown behind the whole profile, like on Steam).
-- The image bytes live here (no other storage service); users point at the
-- current one of each kind by its random key, which also names its URL
-- (/media/<key>), so a new picture is a new, permanently cacheable address.
CREATE TABLE profile_images (
  key TEXT PRIMARY KEY CHECK (length(key) = 32 AND key NOT GLOB '*[^0-9a-f]*'),
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('avatar', 'banner', 'background')),
  mime TEXT NOT NULL CHECK (mime IN ('image/webp', 'image/png', 'image/jpeg')),
  data BLOB NOT NULL,
  created_at INTEGER NOT NULL,
  UNIQUE (user_id, kind)
);
ALTER TABLE users ADD COLUMN avatar_image TEXT;
ALTER TABLE users ADD COLUMN banner_image TEXT;
ALTER TABLE users ADD COLUMN background_image TEXT;
