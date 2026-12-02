// Three static pages, each its own entry.
import { defineConfig } from "vite";
import { resolve } from "node:path";
import { siteHtml } from "./tools/site-html.ts";

export default defineConfig({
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
});
