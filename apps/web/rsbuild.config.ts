import path from "node:path";
import { defineConfig } from "@rsbuild/core";
import { pluginReact } from "@rsbuild/plugin-react";

export default defineConfig({
  plugins: [pluginReact()],
  html: {
    title: "NetworthDB",
    template: "./src/index.html",
    favicon: "./src/assets/icons/favicon.ico",
    appIcon: {
      name: "NetworthDB",
      icons: [
        { src: "./src/assets/icons/android-chrome-192x192.png", size: 192 },
        { src: "./src/assets/icons/android-chrome-512x512.png", size: 512 },
        { src: "./src/assets/icons/maskable-512x512.png", size: 512, purpose: "maskable" },
        { src: "./src/assets/icons/apple-touch-icon.png", size: 180, target: "apple-touch-icon" },
      ],
    },
    meta: { viewport: "width=device-width, initial-scale=1, viewport-fit=cover" },
  },
  source: {
    // Ships TypeScript sources.
    include: [/[\\/]node_modules[\\/]@rsauth[\\/]contracts[\\/]/],
  },
  server: {
    port: 4000,
  },
  resolve: {
    alias: {
      "@web": path.join(import.meta.dirname, "src"),
      "@contracts": path.join(import.meta.dirname, "../../packages/contracts/ts"),
    },
  },
});
