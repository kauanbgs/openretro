import { copyFileSync } from "node:fs";
import { resolve } from "node:path";
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

const PROFILE_PATH = /^\/profile\/[^/?#.]+\/?(?:[?#].*)?$/;

/** Public profiles live at /profile/<username>, all drawn by profile.html.
 * - In dev, those paths serve profile.html.
 * - Built, profile.html loads its files from the site root (the rest of the
 *   site uses relative paths), and is copied to 404.html: hosts without the
 *   rewrite in vercel.json (GitHub Pages) serve it for any unknown path. */
function publicProfiles(): Plugin {
  let outDir = "dist",
    building = false;
  return {
    name: "openretro-public-profiles",
    configResolved(config) {
      outDir = resolve(config.root, config.build.outDir);
      building = config.command === "build";
    },
    configureServer(server) {
      server.middlewares.use((req, _res, next) => {
        if (req.url && PROFILE_PATH.test(req.url)) req.url = "/profile.html";
        next();
      });
    },
    transformIndexHtml: {
      order: "post",
      handler(html, ctx) {
        return ctx.path.endsWith("/profile.html")
          ? html.replace(/(src|href)="\.\//g, '$1="/')
          : html;
      },
    },
    closeBundle() {
      if (building)
        copyFileSync(
          resolve(outDir, "profile.html"),
          resolve(outDir, "404.html"),
        );
    },
  };
}

export default defineConfig({
  plugins: [react(), publicProfiles()],
  base: "./",
  // shared/ is outside this package: its imports must use this package's
  // copies, or the page would run two Reacts.
  resolve: { dedupe: ["react", "react-dom", "lucide-react"] },
  server: { port: 1421, strictPort: true },
  build: {
    target: "es2022",
    rollupOptions: {
      input: {
        main: resolve(__dirname, "index.html"),
        profile: resolve(__dirname, "profile.html"),
      },
    },
  },
});
