import { describe, expect, it } from "vitest";
import {
  PROFILE_BANNERS,
  PROFILE_THEMES,
  USERNAME_PATTERN,
  BIO_LIMIT,
  safeLook,
  profileUrl,
} from "../../shared/profileCosmetics";
import {
  PROFILE_BANNERS as SERVER_BANNERS,
  PROFILE_THEMES as SERVER_THEMES,
  USERNAME as SERVER_USERNAME,
  BIO_LIMIT as SERVER_BIO_LIMIT,
  // @ts-expect-error The Worker module is plain JavaScript without types.
} from "../../party-server/cloudflare/social/profile.mjs";
import { readFileSync } from "node:fs";

const ids = (list: { id: string }[]) => list.map((item) => item.id);

describe("profile looks", () => {
  it("offers exactly what the server stores", () => {
    expect(ids(PROFILE_THEMES)).toEqual(SERVER_THEMES);
    expect(ids(PROFILE_BANNERS)).toEqual(SERVER_BANNERS);
    expect(USERNAME_PATTERN.source).toBe(SERVER_USERNAME.source);
    expect(BIO_LIMIT).toBe(SERVER_BIO_LIMIT);
  });
  it("draws every look and reads unknown ones as the default", () => {
    const css = readFileSync("shared/profileCosmetics.css", "utf8");
    for (const theme of ids(PROFILE_THEMES))
      expect(css).toContain(`.pf-theme-${theme} {`);
    for (const banner of ids(PROFILE_BANNERS).filter((id) => id !== "cover"))
      expect(css).toContain(`.pf-banner-${banner} {`);
    expect(safeLook({ theme: "gone", banner: "grid" })).toEqual({
      theme: "classic",
      banner: "grid",
    });
  });
  it("links to the website", () => {
    expect(profileUrl("kauanbgs")).toBe(
      "https://www.openretro.com.br/profile/kauanbgs",
    );
  });
});
