import { defineConfig, devices } from "@playwright/test";

const baseURL = process.env.ADMIN_BASE_URL ?? "http://localhost:5173";

export default defineConfig({
  testDir: "./tests/e2e",
  fullyParallel: false,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 1 : 0,
  workers: 1,
  // The acceptance run starts a cold Vite dev server, so the first visit to a
  // lazy page includes its on-demand transform. Allow for that compile without
  // weakening any assertion: every locator still has to become visible.
  timeout: 60_000,
  expect: { timeout: 20_000 },
  reporter: [["list"], ["html", { outputFolder: "playwright-report", open: "never" }]],
  use: {
    baseURL,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    video: "off",
    viewport: { width: 1440, height: 1080 },
    launchOptions: { args: ["--disable-dev-shm-usage"] },
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"] } }],
  webServer: [
    {
      command: "node tests/fixtures/mock-api.mjs",
      url: "http://127.0.0.1:8080/healthz",
      reuseExistingServer: !process.env.CI,
      timeout: 20_000,
    },
    {
      command: "npm run dev -- --port 5173 --strictPort",
      url: "http://localhost:5173/admin/",
      reuseExistingServer: !process.env.CI,
      timeout: 60_000,
    },
  ],
});
