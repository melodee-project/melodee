import { defineConfig, devices } from "@playwright/test";

const baseURL = process.env.AUTH_UI_BASE_URL ?? "https://localhost:8443";

export default defineConfig({
  testDir: "tests/integration",
  testMatch: "*.spec.ts",
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 300_000,
  expect: { timeout: 10_000 },
  reporter: [
    ["list"],
    [
      "json",
      {
        outputFile:
          process.env.PLAYWRIGHT_JSON_OUTPUT ?? "test-results/integration-results.json",
      },
    ],
  ],
  use: {
    baseURL,
    ignoreHTTPSErrors: false,
    trace: "off",
    screenshot: "off",
    video: "off",
    serviceWorkers: "block",
  },
  projects: [
    {
      name: "chromium",
      use: { ...devices["Desktop Chrome"] },
    },
  ],
});
