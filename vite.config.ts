// Three static pages, each its own entry.
//
// GitHub Pages serves the site from a sub-path, so `vite build --mode pages`
// (npm run build:pages) builds for it. The base lives here, not on the command
// line, because Git Bash rewrites an argument like /trapscript-showcase/ into a
// Windows path. Everything else builds and serves from the root.
import { defineConfig } from "vite";
import { resolve } from "node:path";
import { siteHtml } from "./tools/site-html.ts";

const PAGES_BASE = "/trapscript-showcase/";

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
