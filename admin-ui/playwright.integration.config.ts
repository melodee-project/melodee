import { defineConfig, devices } from "@playwright/test";

export default defineConfig({
  testDir: "./tests/integration",
  testMatch: "**/*.spec.ts",
  fullyParallel: false,
  workers: 1,
  timeout: 60_000,
  expect: { timeout: 15_000 },
  reporter: [["list"]],
  use: {
    baseURL: process.env.INTEGRATION_BASE_URL ?? "http://localhost:5174",
    storageState: process.env.INTEGRATION_STORAGE_STATE,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    video: "off",
    viewport: { width: 1440, height: 1080 },
    launchOptions: { args: ["--disable-dev-shm-usage"] },
  },
  projects: [{ name: "real-stack", use: { ...devices["Desktop Chrome"] } }],
});
