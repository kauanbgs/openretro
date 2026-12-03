import { describe, expect, it } from "vitest";
import { IMAGE_SPECS, mediaUrl, placement } from "./profileImages";
import {
  IMAGE_KINDS,
  imageInfo,
  // @ts-expect-error The Worker module is plain JavaScript without types.
} from "../../party-server/cloudflare/social/media.mjs";

describe("profile pictures", () => {
  it("never makes a picture the server would refuse", () => {
    for (const [kind, spec] of Object.entries(IMAGE_SPECS)) {
      const server = IMAGE_KINDS[kind];
      expect(spec.maxBytes).toBeLessThanOrEqual(server.maxBytes);
      expect(spec.width).toBeLessThanOrEqual(server.maxWidth);
      expect(spec.height).toBeLessThanOrEqual(server.maxHeight);
    }
  });
  it("crops pictures to fill their space", () => {
    expect(
      placement({ width: 1000, height: 1000 }, IMAGE_SPECS.background),
    ).toEqual({
      x: 0,
      y: -420,
      width: 1920,
      height: 1920,
    });
    expect(placement({ width: 1000, height: 500 }, IMAGE_SPECS.avatar)).toEqual(
      {
        x: -256,
        y: 0,
        width: 1024,
        height: 512,
      },
    );
  });
  it("only links to the account service's own pictures", () => {
    expect(mediaUrl("/media/0123456789abcdef0123456789abcdef")).toBe(
      "https://party.openretro.com.br/media/0123456789abcdef0123456789abcdef",
    );
    expect(mediaUrl("https://evil.test/x.png")).toBeNull();
    expect(mediaUrl(null)).toBeNull();
  });
  it("reads the size of PNG, JPEG and WebP pictures", () => {
    const png = new Uint8Array(40);
    png.set([
      0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 73, 72, 68,
      82,
    ]);
    new DataView(png.buffer).setUint32(16, 300);
    new DataView(png.buffer).setUint32(20, 200);
    expect(imageInfo(png)).toEqual({
      mime: "image/png",
      width: 300,
      height: 200,
    });
    const jpeg = new Uint8Array([
      0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 17, 8, 0, 200, 1, 44,
      3, 0, 0, 0, 0,
    ]);
    expect(imageInfo(jpeg)).toEqual({
      mime: "image/jpeg",
      width: 300,
      height: 200,
    });
    const webp = new Uint8Array(32);
    webp.set([
      ...new TextEncoder().encode("RIFF"),
      0,
      0,
      0,
      0,
      ...new TextEncoder().encode("WEBPVP8X"),
    ]);
    webp.set([43, 1, 0, 199, 0, 0], 24);
    expect(imageInfo(webp)).toEqual({
      mime: "image/webp",
      width: 300,
      height: 200,
    });
    expect(
      imageInfo(new TextEncoder().encode("<svg onload=alert(1)>")),
    ).toBeNull();
  });
});
