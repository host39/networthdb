import { defineConfig } from "@rstest/core";

export default defineConfig({
  resolve: {
    alias: {
      "@web": new URL("./src", import.meta.url).pathname,
      "@contracts": new URL("../../packages/contracts/ts", import.meta.url).pathname,
    },
  },
});
