// Three static pages, each its own entry.
import { defineConfig } from "vite";
import { resolve } from "node:path";

export default defineConfig({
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
