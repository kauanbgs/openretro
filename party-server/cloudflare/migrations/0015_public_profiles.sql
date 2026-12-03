-- Public profiles at openretro.com.br/profile/<username>, with the look the
-- player picks: a theme, a banner, an avatar frame and a short bio.
-- The page shows identity only; recent games appear there only if the player
-- turns that on (public_history), on top of sharing them with friends.
ALTER TABLE users ADD COLUMN username TEXT CHECK (username IS NULL OR (length(username) BETWEEN 3 AND 20 AND username NOT GLOB '*[^a-z0-9_]*'));
CREATE UNIQUE INDEX users_username ON users(username);
ALTER TABLE users ADD COLUMN bio TEXT CHECK (bio IS NULL OR length(bio) <= 200);
ALTER TABLE users ADD COLUMN profile_theme TEXT NOT NULL DEFAULT 'classic';
ALTER TABLE users ADD COLUMN profile_banner TEXT NOT NULL DEFAULT 'cover';
ALTER TABLE users ADD COLUMN profile_frame TEXT NOT NULL DEFAULT 'none';
ALTER TABLE users ADD COLUMN public_profile INTEGER NOT NULL DEFAULT 1 CHECK (public_profile IN (0, 1));
ALTER TABLE users ADD COLUMN public_history INTEGER NOT NULL DEFAULT 0 CHECK (public_history IN (0, 1));
-- Whoever hid their account from discovery keeps it off the web too.
UPDATE users SET public_profile = discoverable;
-- Existing players get the name part of their friend code as their username;
-- when two share it, the oldest account keeps it and the others pick one.
UPDATE users SET username = substr(friend_code, 1, instr(friend_code, '#') - 1)
WHERE display_name IS NOT NULL
  AND length(substr(friend_code, 1, instr(friend_code, '#') - 1)) >= 3
  -- RESERVED_USERNAMES in social/profile.mjs.
  AND substr(friend_code, 1, instr(friend_code, '#') - 1) NOT IN
    ('jogador', 'admin', 'administrador', 'api', 'app', 'help', 'ajuda', 'login',
     'me', 'moderador', 'mod', 'openretro', 'party', 'play', 'privacidade',
     'profile', 'perfil', 'root', 'settings', 'staff', 'suporte', 'support', 'system')
  AND NOT EXISTS (
    SELECT 1 FROM users older
    WHERE substr(older.friend_code, 1, instr(older.friend_code, '#') - 1)
        = substr(users.friend_code, 1, instr(users.friend_code, '#') - 1)
      AND older.display_name IS NOT NULL
      AND (older.created_at < users.created_at
        OR (older.created_at = users.created_at AND older.id < users.id))
  );
