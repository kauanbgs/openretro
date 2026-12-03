// Public profiles (openretro.com.br/profile/<username>) and their look.
//
// The ids below are the ones in shared/profileCosmetics.ts, which draws them;
// src/services/profileCosmetics.test.ts keeps the two lists identical.
import { AccountError } from "./http.mjs";
import { quota } from "./limits.mjs";

export const PROFILE_THEMES = [
  "classic",
  "midnight",
  "crimson",
  "forest",
  "ocean",
  "sunset",
  "synthwave",
  "handheld",
  "paper",
];
export const PROFILE_BANNERS = [
  "cover",
  "dusk",
  "grid",
  "stars",
  "aurora",
  "pixels",
  "lava",
  "circuit",
  "waves",
];
export const PROFILE_FRAMES = [
  "none",
  "gold",
  "neon",
  "pixel",
  "rainbow",
  "flame",
  "ice",
  "cartridge",
];
/** Names a profile URL cannot take. The migration (0015) skips them too. */
export const RESERVED_USERNAMES = new Set([
  "jogador",
  "admin",
  "administrador",
  "api",
  "app",
  "help",
  "ajuda",
  "login",
  "me",
  "moderador",
  "mod",
  "openretro",
  "party",
  "play",
  "privacidade",
  "profile",
  "perfil",
  "root",
  "settings",
  "staff",
  "suporte",
  "support",
  "system",
]);
export const USERNAME = /^[a-z0-9_]{3,20}$/;
export const BIO_LIMIT = 200;

export function chosenUsername(value) {
  const name = typeof value === "string" ? value.trim().toLowerCase() : "";
  if (!USERNAME.test(name))
    throw new AccountError(
      400,
      "Use de 3 a 20 letras, números ou _ no nome de usuário.",
    );
  if (RESERVED_USERNAMES.has(name))
    throw new AccountError(400, "Esse nome de usuário é reservado.");
  return name;
}
/** The bio as stored: trimmed, line breaks kept, null when empty. */
export function chosenBio(value) {
  if (typeof value !== "string")
    throw new AccountError(400, "Dados do perfil inválidos.");
  const bio = value.replace(/\r\n?/g, "\n").trim();
  if (
    [...bio].length > BIO_LIMIT ||
    /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/u.test(bio.replace(/\n/g, "")) ||
    /\n{3,}/.test(bio)
  )
    throw new AccountError(
      400,
      `Use até ${BIO_LIMIT} caracteres na descrição, sem caracteres de controle.`,
    );
  return bio || null;
}
export function chosenCosmetic(kind, value) {
  const list = { theme: PROFILE_THEMES, banner: PROFILE_BANNERS, frame: PROFILE_FRAMES }[kind];
  if (!list.includes(value))
    throw new AccountError(400, "Escolha uma das opções do OpenRetro.");
  return value;
}
/** A stored id the current list no longer has reads as the default. */
const known = (list, value) => (list.includes(value) ? value : list[0]);
/** The look, as every profile view sends it. */
export function profileLook(row) {
  return {
    username: row.username ?? null,
    bio: row.bio ?? null,
    theme: known(PROFILE_THEMES, row.profile_theme),
    banner: known(PROFILE_BANNERS, row.profile_banner),
    frame: known(PROFILE_FRAMES, row.profile_frame),
  };
}

/** A username for a player who just chose a name and has none: the name part
 * of the friend code, or that plus the tag when it is taken. */
export async function assignUsername(db, user) {
  if (user.username || !user.display_name) return user;
  const [prefix, tag] = user.friend_code.split("#");
  for (const candidate of [prefix, `${prefix}_${tag}`]) {
    if (!USERNAME.test(candidate) || RESERVED_USERNAMES.has(candidate))
      continue;
    const updated = await db
      .prepare(
        `UPDATE users SET username = ? WHERE id = ? AND username IS NULL
        AND NOT EXISTS (SELECT 1 FROM users other WHERE other.username = ?) RETURNING *`,
      )
      .bind(candidate, user.id, candidate)
      .first()
      .catch(() => null);
    if (updated) return updated;
  }
  return user;
}

/** GET /api/profile/<username>: what anyone may see, no sign-in. */
export async function publicProfileRoute(request, env, url, { db, now }) {
  if (request.method !== "GET") throw new AccountError(405, "Método inválido.");
  const name = decodeURIComponent(
    url.pathname.slice("/api/profile/".length),
  ).toLowerCase();
  if (url.search || !USERNAME.test(name))
    throw new AccountError(404, "Este perfil não existe ou é privado.");
  await quota(
    db,
    env.AUTH_PEPPER,
    "public-profile",
    request.headers.get("CF-Connecting-IP") || "local",
    240,
    now,
  );
  const row = await db
    .prepare(
      `SELECT id, username, display_name, friend_code, avatar, bio, profile_theme,
      profile_banner, profile_frame, public_history, share_history, created_at
      FROM users WHERE username = ? AND public_profile = 1 AND display_name IS NOT NULL`,
    )
    .bind(name)
    .first();
  if (!row) throw new AccountError(404, "Este perfil não existe ou é privado.");
  // Public games need both switches: shared with friends, and with everyone.
  const historyVisible = Boolean(row.public_history && row.share_history);
  const recentGames = historyVisible
    ? (
        await db
          .prepare(
            "SELECT title,console,cover,last_played_at AS lastPlayedAt,play_seconds AS playSeconds FROM recent_games WHERE user_id=? ORDER BY last_played_at DESC,title,console LIMIT 10",
          )
          .bind(row.id)
          .all()
      ).results
    : [];
  return {
    data: {
      displayName: row.display_name,
      friendCode: row.friend_code,
      avatar: row.avatar ?? 0,
      createdAt: row.created_at,
      ...profileLook(row),
      historyVisible,
      recentGames,
    },
    // Short, shared caching: a changed look shows up within a minute.
    headers: { "Cache-Control": "public, max-age=60" },
  };
}
