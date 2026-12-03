// Players' own pictures for their icon, profile banner and profile background.
// Every picture is resized and re-encoded here before upload, so what the
// server stores is a small, plain image (party-server/cloudflare/social/media.mjs
// checks the same limits).
import defaultOrigin from "../../src-tauri/src/remote_play/party-url.txt?raw";

export type ImageKind = "avatar" | "banner" | "background";
interface Spec {
  width: number;
  height: number;
  maxBytes: number;
}
export const IMAGE_SPECS: Record<ImageKind, Spec> = {
  avatar: { width: 512, height: 512, maxBytes: 200_000 },
  banner: { width: 1500, height: 500, maxBytes: 600_000 },
  background: { width: 1920, height: 1080, maxBytes: 900_000 },
};
/** Files the picker offers; anything the browser can draw works. */
export const IMAGE_ACCEPT =
  "image/png,image/jpeg,image/webp,image/gif,image/bmp";

const ORIGIN = (import.meta.env.VITE_SOCIAL_URL || defaultOrigin).trim();
/** The full address of a picture the account service sent as /media/<key>. */
export function mediaUrl(path: string | null | undefined) {
  if (!path || !/^\/media\/[0-9a-f]{32}$/.test(path)) return null;
  return new URL(path, ORIGIN).href;
}

/** Where the source lands on the canvas: it fills it, cropped to the middle. */
export function placement(
  source: { width: number; height: number },
  spec: Pick<Spec, "width" | "height">,
) {
  const scale = Math.max(
    spec.width / source.width,
    spec.height / source.height,
  );
  const width = source.width * scale,
    height = source.height * scale;
  return {
    x: (spec.width - width) / 2,
    y: (spec.height - height) / 2,
    width,
    height,
  };
}

function encode(canvas: HTMLCanvasElement, type: string, quality: number) {
  return new Promise<Blob | null>((resolve) =>
    canvas.toBlob(resolve, type, quality),
  );
}
async function toBase64(blob: Blob) {
  const bytes = new Uint8Array(await blob.arrayBuffer());
  let text = "";
  for (let i = 0; i < bytes.length; i += 0x8000)
    text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(text);
}

export class ImageError extends Error {}

/** The file as base64, ready for accountApi.image. */
export async function prepareImage(file: File, kind: ImageKind) {
  const spec = IMAGE_SPECS[kind];
  if (!file.type.startsWith("image/") || file.size > 25_000_000)
    throw new ImageError("Escolha uma imagem PNG, JPEG, WebP ou GIF.");
  let bitmap: ImageBitmap;
  try {
    bitmap = await createImageBitmap(file);
  } catch {
    throw new ImageError("Não foi possível abrir esta imagem.");
  }
  try {
    for (let shrink = 1; shrink >= 0.5; shrink -= 0.25) {
      const canvas = document.createElement("canvas");
      canvas.width = Math.round(spec.width * shrink);
      canvas.height = Math.round(spec.height * shrink);
      const context = canvas.getContext("2d")!;
      context.imageSmoothingQuality = "high";
      const at = placement(bitmap, {
        width: canvas.width,
        height: canvas.height,
      });
      context.drawImage(bitmap, at.x, at.y, at.width, at.height);
      // WebP is small. Browsers that cannot write it (WebKit on Linux) fall
      // back to JPEG.
      for (const quality of [0.86, 0.72, 0.58]) {
        let blob = await encode(canvas, "image/webp", quality);
        if (blob?.type !== "image/webp")
          blob = await encode(canvas, "image/jpeg", quality);
        if (blob && blob.size <= spec.maxBytes) return toBase64(blob);
      }
    }
  } finally {
    bitmap.close();
  }
  throw new ImageError("Esta imagem ficou grande demais. Tente outra.");
}
