import { readFileSync } from "node:fs";
import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";
import type { Plugin } from "vite";

// The development proxy keeps the browser on one origin. Production is served
// by the reverse proxy in deploy/nginx and never builds a cross-origin API URL
// into the bundle.
const apiProxyTarget = process.env.VITE_API_PROXY ?? "http://127.0.0.1:8080";

const pkg = JSON.parse(
  readFileSync(new URL("./package.json", import.meta.url), "utf8"),
) as {
  version: string;
};
const metadata = JSON.parse(
  readFileSync(new URL("./release-metadata.json", import.meta.url), "utf8"),
) as { supportedApiContract: string; releaseStatus: string };
const sourceRevision = process.env.SOURCE_REVISION ?? "development";

function versionAsset(): Plugin {
  return {
    name: "melodee-version-asset",
    generateBundle() {
      this.emitFile({
        type: "asset",
        fileName: "version.json",
        source: `${JSON.stringify(
          {
            application: "melodee-auth-ui",
            version: pkg.version,
            releaseStatus: metadata.releaseStatus,
            supportedApiContract: metadata.supportedApiContract,
            sourceRevision,
          },
          null,
          2,
        )}\n`,
      });
    },
  };
}

export default defineConfig({
  plugins: [react(), versionAsset()],
  define: {
    __APP_VERSION__: JSON.stringify(pkg.version),
    __SUPPORTED_API_CONTRACT__: JSON.stringify(metadata.supportedApiContract),
    __SOURCE_REVISION__: JSON.stringify(sourceRevision),
  },
  css: {
    modules: {
      localsConvention: "camelCaseOnly",
    },
  },
  build: {
    target: "es2022",
    sourcemap: false,
  },
  test: {
    environment: "jsdom",
    setupFiles: ["./src/test/setup.ts"],
    globals: true,
    restoreMocks: true,
    include: ["src/**/*.test.{ts,tsx}"],
    exclude: ["tests/e2e/**", "node_modules/**", "dist/**"],
  },
  server: {
    proxy: {
      "/api": {
        target: apiProxyTarget,
        changeOrigin: false,
      },
      "/healthz": {
        target: apiProxyTarget,
        changeOrigin: false,
      },
    },
  },
});
