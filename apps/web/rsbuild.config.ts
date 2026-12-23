import path from "node:path";
import { defineConfig } from "@rsbuild/core";
import { pluginReact } from "@rsbuild/plugin-react";
import { pluginPwa } from "#pwa";

export default defineConfig({
  plugins: [
    pluginReact(),
    pluginPwa({
      serverPaths: ["/api", "/health", "/.well-known", "/mcp", "/authorize", "/token", "/register"],
    }),
  ],
  html: {
    title: "NetworthDB",
    template: "./src/index.html",
    favicon: "./src/assets/icons/favicon.ico",
    appIcon: {
      icons: [
        { src: "./src/assets/icons/apple-touch-icon.png", size: 180, target: "apple-touch-icon" },
      ],
    },
    meta: {
      viewport: "width=device-width, initial-scale=1, viewport-fit=cover",
      "theme-color-light": {
        name: "theme-color",
        content: "#ffffff",
        media: "(prefers-color-scheme: light)",
      },
      "theme-color-dark": {
        name: "theme-color",
        content: "#0e151f",
        media: "(prefers-color-scheme: dark)",
      },
    },
    tags: [{ tag: "link", attrs: { rel: "manifest", href: "/manifest.webmanifest" } }],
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
