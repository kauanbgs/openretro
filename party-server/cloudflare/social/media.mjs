// Players' own pictures: icon, profile banner and profile background.
//
// The app resizes and re-encodes every picture before sending it
// (src/services/profileImages.ts). The server still checks the format from
// its first bytes, the size in bytes and the size in pixels, and serves each
// one only as an image, so a file cannot pass for a page or script.
import { AccountError, readJson } from "./http.mjs";
import { quota } from "./limits.mjs";

export const IMAGE_KINDS = {
  avatar: { maxBytes: 200_000, maxWidth: 1024, maxHeight: 1024 },
  banner: { maxBytes: 600_000, maxWidth: 2400, maxHeight: 1200 },
  background: { maxBytes: 1_000_000, maxWidth: 2560, maxHeight: 1600 },
};
const KEY = /^[0-9a-f]{32}$/;
/** Where the picture with this key is served; null for none. */
export const mediaPath = (key) => (key && KEY.test(key) ? `/media/${key}` : null);
/** The picture fields every view of a player sends. */
export const imageViews = (row) => ({
  avatarImage: mediaPath(row.avatar_image),
  bannerImage: mediaPath(row.banner_image),
  backgroundImage: mediaPath(row.background_image),
});

const u16be = (b, i) => (b[i] << 8) | b[i + 1];
const u24le = (b, i) => b[i] | (b[i + 1] << 8) | (b[i + 2] << 16);
const u32be = (b, i) => ((b[i] << 24) >>> 0) + ((b[i + 1] << 16) | (b[i + 2] << 8) | b[i + 3]);
/** The format and size in pixels, read from the file's own headers. */
export function imageInfo(bytes) {
  const b = bytes;
  // PNG: signature, then the IHDR chunk with width and height.
  if (
    b.length > 24 &&
    [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a].every((v, i) => b[i] === v) &&
    String.fromCharCode(...b.slice(12, 16)) === "IHDR"
  )
    return { mime: "image/png", width: u32be(b, 16), height: u32be(b, 20) };
  // WebP: RIFF....WEBP, then a VP8, VP8L or VP8X chunk.
  if (
    b.length > 30 &&
    String.fromCharCode(...b.slice(0, 4)) === "RIFF" &&
    String.fromCharCode(...b.slice(8, 12)) === "WEBP"
  ) {
    const chunk = String.fromCharCode(...b.slice(12, 16));
    if (chunk === "VP8X")
      return { mime: "image/webp", width: u24le(b, 24) + 1, height: u24le(b, 27) + 1 };
    if (chunk === "VP8L" && b[20] === 0x2f) {
      const bits = b[21] | (b[22] << 8) | (b[23] << 16) | (b[24] << 24);
      return {
        mime: "image/webp",
        width: (bits & 0x3fff) + 1,
        height: ((bits >>> 14) & 0x3fff) + 1,
      };
    }
    if (chunk === "VP8 " && b[23] === 0x9d && b[24] === 0x01 && b[25] === 0x2a)
      return {
        mime: "image/webp",
        width: (b[26] | (b[27] << 8)) & 0x3fff,
        height: (b[28] | (b[29] << 8)) & 0x3fff,
      };
    return null;
  }
  // JPEG: walk the segments up to the frame header (SOFn).
  if (b.length > 4 && b[0] === 0xff && b[1] === 0xd8) {
    let i = 2;
    while (i + 9 < b.length) {
      if (b[i] !== 0xff) return null;
      const marker = b[i + 1];
      if (marker === 0xff) {
        i++;
        continue;
      }
      const length = u16be(b, i + 2);
      if (
        marker >= 0xc0 &&
        marker <= 0xcf &&
        ![0xc4, 0xc8, 0xcc].includes(marker)
      )
        return { mime: "image/jpeg", width: u16be(b, i + 7), height: u16be(b, i + 5) };
      if (length < 2) return null;
      i += 2 + length;
    }
  }
  return null;
}

function decodeBase64(value) {
  if (typeof value !== "string" || !/^[A-Za-z0-9+/]+={0,2}$/.test(value))
    throw new AccountError(400, "Imagem inválida.");
  try {
    const text = atob(value);
    const bytes = new Uint8Array(text.length);
    for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i);
    return bytes;
  } catch {
    throw new AccountError(400, "Imagem inválida.");
  }
}
const randomKey = () =>
  [...crypto.getRandomValues(new Uint8Array(16))]
    .map((v) => v.toString(16).padStart(2, "0"))
    .join("");

/** PUT /api/account/image/<kind> {image: base64} sets it; DELETE removes it. */
export async function imageRoute(request, env, url, { db, user, now }) {
  const kind = url.pathname.slice("/api/account/image/".length);
  const limits = Object.hasOwn(IMAGE_KINDS, kind) ? IMAGE_KINDS[kind] : null;
  if (!limits || url.search) throw new AccountError(404, "Página não encontrada.");
  if (!["PUT", "DELETE"].includes(request.method))
    throw new AccountError(405, "Método inválido.");
  await quota(db, env.AUTH_PEPPER, "profile-image", user.id, 30, now);
  const column = `${kind}_image`;
  if (request.method === "DELETE") {
    const [, updated] = await db.batch([
      db
        .prepare("DELETE FROM profile_images WHERE user_id=? AND kind=?")
        .bind(user.id, kind),
      db
        .prepare(`UPDATE users SET ${column}=NULL WHERE id=? RETURNING *`)
        .bind(user.id),
    ]);
    return updated.results[0];
  }
  // Base64 grows the bytes by a third; leave room for the JSON around it.
  const body = await readJson(request, Math.ceil((limits.maxBytes * 4) / 3) + 256);
  if (Object.keys(body).some((key) => key !== "image"))
    throw new AccountError(400, "Imagem inválida.");
  const bytes = decodeBase64(body.image);
  if (bytes.length > limits.maxBytes)
    throw new AccountError(413, "A imagem é grande demais.");
  const info = imageInfo(bytes);
  if (
    !info ||
    info.width < 1 ||
    info.height < 1 ||
    info.width > limits.maxWidth ||
    info.height > limits.maxHeight
  )
    throw new AccountError(400, "Use uma imagem PNG, JPEG ou WebP.");
  const key = randomKey();
  const [, , updated] = await db.batch([
    db
      .prepare("DELETE FROM profile_images WHERE user_id=? AND kind=?")
      .bind(user.id, kind),
    db
      .prepare(
        "INSERT INTO profile_images (key, user_id, kind, mime, data, created_at) VALUES (?, ?, ?, ?, ?, ?)",
      )
      .bind(key, user.id, kind, info.mime, bytes, now),
    db
      .prepare(`UPDATE users SET ${column}=? WHERE id=? RETURNING *`)
      .bind(key, user.id),
  ]);
  return updated.results[0];
}

/** GET /media/<key>: the picture, cacheable forever since keys never change. */
export async function mediaResponse(request, env, url) {
  const key = url.pathname.slice("/media/".length);
  const headers = {
    "X-Content-Type-Options": "nosniff",
    "Content-Security-Policy": "default-src 'none'; sandbox",
    "Cross-Origin-Resource-Policy": "cross-origin",
    "Referrer-Policy": "no-referrer",
  };
  if (!["GET", "HEAD"].includes(request.method))
    return new Response(null, { status: 405, headers });
  const row =
    KEY.test(key) && !url.search && env.SOCIAL_DB
      ? await env.SOCIAL_DB.prepare(
          "SELECT mime, data FROM profile_images WHERE key=?",
        )
          .bind(key)
          .first()
          .catch(() => null)
      : null;
  if (!row)
    return new Response(null, {
      status: 404,
      headers: { ...headers, "Cache-Control": "public, max-age=60" },
    });
  return new Response(request.method === "HEAD" ? null : new Uint8Array(row.data), {
    headers: {
      ...headers,
      "Content-Type": row.mime,
      "Content-Disposition": "inline",
      "Cache-Control": "public, max-age=31536000, immutable",
    },
  });
}
