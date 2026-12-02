// Three static pages, each its own entry.
//
// `vite build --mode pages` (npm run build:pages) builds for GitHub Pages. The
// site has its own domain there, so it is served from the root; if it ever moves
// back to github.io/trapscript-showcase/, set PAGES_BASE to that sub-path. The
// base lives here, not on the command line, because Git Bash rewrites an argument
// like /trapscript-showcase/ into a Windows path.
import { defineConfig } from "vite";
import { resolve } from "node:path";
import { siteHtml } from "./tools/site-html.ts";

const PAGES_BASE = "/";

export default defineConfig(({ mode }) => ({
  base: mode === "pages" ? PAGES_BASE : "/",
  plugins: [siteHtml()],
  // the interpreter's worker loads the wasm glue with a dynamic import
  worker: { format: "es" },
  build: {
    rollupOptions: {
      input: {
        index: resolve(import.meta.dirname, "index.html"),
        play: resolve(import.meta.dirname, "play.html"),
        tour: resolve(import.meta.dirname, "tour.html"),
      },
    },
  },
}));
